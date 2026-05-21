use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::broadcast;
use tokio::time::{self, MissedTickBehavior};
use uuid::Uuid;

use crate::agent::scheduler::Scheduler;
use crate::context::JobState;
use crate::control_plane::{
    ClaimTaskRequest, CompleteTaskRequest, ControlPlaneManager, ControlTaskState,
    ControlTreeTaskRecord, FailAttemptRequest, StartAttemptRequest,
};
use crate::db::Database;
use crate::history::JobEventRecord;

const DISPATCHER_ASSIGNEE_TYPE_AGENT_JOB: &str = "agent_job";
const DEFAULT_DISPATCH_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_BATCH_SIZE: i64 = 16;
const COMPLETION_SUMMARY_LIMIT: usize = 800;
const EVENT_SNAPSHOT_LIMIT: i64 = 12;

pub struct ControlPlaneDispatcher {
    db: Arc<dyn Database>,
    scheduler: Arc<Scheduler>,
    manager: ControlPlaneManager,
    interval: Duration,
    batch_size: i64,
}

impl ControlPlaneDispatcher {
    pub fn new(db: Arc<dyn Database>, scheduler: Arc<Scheduler>) -> Self {
        Self {
            db,
            scheduler,
            manager: ControlPlaneManager,
            interval: DEFAULT_DISPATCH_INTERVAL,
            batch_size: DEFAULT_BATCH_SIZE,
        }
    }

    pub fn spawn(self, mut shutdown_rx: broadcast::Receiver<()>) {
        tokio::spawn(async move {
            let mut ticker = time::interval(self.interval);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    _ = shutdown_rx.recv() => {
                        tracing::debug!("Control-plane dispatcher shutting down");
                        break;
                    }
                    _ = ticker.tick() => {
                        self.tick().await;
                    }
                }
            }
        });
    }

    async fn tick(&self) {
        let dispatched = dispatch_pending_tasks_with_launcher(
            Arc::clone(&self.db),
            &self.manager,
            self.batch_size,
            |task| async move { self.launch_agent_job(&task).await },
        )
        .await;
        if dispatched > 0 {
            tracing::info!(count = dispatched, "Control-plane dispatcher launched jobs");
        }

        let reconciled =
            reconcile_running_tasks(Arc::clone(&self.db), &self.manager, self.batch_size).await;
        if reconciled > 0 {
            tracing::info!(
                count = reconciled,
                "Control-plane dispatcher reconciled jobs"
            );
        }
    }

    async fn launch_agent_job(&self, task: &ControlTreeTaskRecord) -> Result<Uuid, String> {
        let metadata = json!({
            "control_plane": {
                "task_id": task.task_id,
                "root_task_id": task.root_task_id,
                "source_system": task.source_system,
                "channel_id": task.channel_id,
                "external_thread_id": task.external_thread_id,
                "project_id": task.project_id,
                "session_id": task.session_id,
                "requested_mode": task.requested_mode,
            }
        });

        self.scheduler
            .dispatch_job(
                &task.user_id,
                task.title.as_str(),
                task.goal.as_str(),
                Some(metadata),
            )
            .await
            .map_err(|e| e.to_string())
    }
}

async fn dispatch_pending_tasks_with_launcher<F, Fut>(
    db: Arc<dyn Database>,
    manager: &ControlPlaneManager,
    limit: i64,
    mut launch: F,
) -> usize
where
    F: FnMut(ControlTreeTaskRecord) -> Fut,
    Fut: std::future::Future<Output = Result<Uuid, String>>,
{
    let tasks = match db.list_control_tree_tasks_for_dispatcher(limit).await {
        Ok(tasks) => tasks,
        Err(error) => {
            tracing::warn!("Control-plane dispatcher failed to list queued tasks: {error}");
            return 0;
        }
    };

    let mut dispatched = 0usize;
    for task in tasks {
        if task.status != ControlTaskState::Queued || task.current_assignment_id.is_some() {
            continue;
        }

        let job_id = match launch(task.clone()).await {
            Ok(job_id) => job_id,
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    "Control-plane dispatcher failed to launch job: {error}"
                );
                continue;
            }
        };

        let assignment = match manager
            .claim_task(
                &task.task_id,
                ClaimTaskRequest {
                    assignee_type: DISPATCHER_ASSIGNEE_TYPE_AGENT_JOB.to_string(),
                    assignee_id: job_id.to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(Arc::clone(&db)),
            )
            .await
        {
            Ok(assignment) => assignment,
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    job_id = %job_id,
                    "Control-plane dispatcher failed to claim task: {}",
                    error.to_envelope().error.message
                );
                continue;
            }
        };

        if let Err(error) = manager
            .start_attempt(
                &task.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id.clone()),
                },
                Some(Arc::clone(&db)),
            )
            .await
        {
            tracing::warn!(
                task_id = %task.task_id,
                assignment_id = %assignment.assignment_id,
                job_id = %job_id,
                "Control-plane dispatcher failed to start attempt: {}",
                error.to_envelope().error.message
            );
            continue;
        }

        dispatched += 1;
        tracing::info!(
            task_id = %task.task_id,
            assignment_id = %assignment.assignment_id,
            job_id = %job_id,
            "Control-plane dispatcher linked queued task to agent job"
        );
    }

    dispatched
}

async fn reconcile_running_tasks(
    db: Arc<dyn Database>,
    manager: &ControlPlaneManager,
    limit: i64,
) -> usize {
    let tasks = match db.list_control_tree_tasks_for_dispatcher(limit).await {
        Ok(tasks) => tasks,
        Err(error) => {
            tracing::warn!("Control-plane dispatcher failed to list running tasks: {error}");
            return 0;
        }
    };

    let mut reconciled = 0usize;
    for task in tasks {
        if task.status != ControlTaskState::Running {
            continue;
        }

        let Some(current_assignment_id) = task.current_assignment_id.clone() else {
            continue;
        };

        let assignments = match db.list_control_task_assignments(&task.task_id).await {
            Ok(assignments) => assignments,
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    "Control-plane dispatcher failed to load assignments: {error}"
                );
                continue;
            }
        };
        let Some(assignment) = assignments.into_iter().find(|assignment| {
            assignment.assignment_id == current_assignment_id
                && assignment.assignee_type == DISPATCHER_ASSIGNEE_TYPE_AGENT_JOB
        }) else {
            continue;
        };

        let Ok(job_id) = Uuid::parse_str(&assignment.assignee_id) else {
            tracing::warn!(
                task_id = %task.task_id,
                assignment_id = %assignment.assignment_id,
                assignee_id = %assignment.assignee_id,
                "Control-plane dispatcher found non-UUID agent_job assignee_id"
            );
            continue;
        };

        let Some(job_ctx) = (match db.get_job(job_id).await {
            Ok(job) => job,
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    job_id = %job_id,
                    "Control-plane dispatcher failed to load job context: {error}"
                );
                continue;
            }
        }) else {
            continue;
        };

        if matches!(
            job_ctx.state,
            JobState::Pending | JobState::InProgress | JobState::Stuck
        ) {
            continue;
        }

        let attempt_id = match latest_active_attempt_id(db.as_ref(), &task.task_id).await {
            Some(attempt_id) => attempt_id,
            None => {
                tracing::warn!(
                    task_id = %task.task_id,
                    job_id = %job_id,
                    "Control-plane dispatcher found no active attempt to reconcile"
                );
                continue;
            }
        };

        let job_events = match db.list_job_events(job_id, Some(EVENT_SNAPSHOT_LIMIT)).await {
            Ok(events) => events,
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    job_id = %job_id,
                    "Control-plane dispatcher failed to load job events: {error}"
                );
                Vec::new()
            }
        };

        let reconciled_task = match job_ctx.state {
            JobState::Completed | JobState::Submitted | JobState::Accepted => {
                let summary = completion_summary(&task, job_id, &job_events);
                manager
                    .complete_task(
                        &task.task_id,
                        CompleteTaskRequest {
                            summary,
                            attempt_id: Some(attempt_id.clone()),
                            artifacts_json: Value::Array(Vec::new()),
                            evidence_json: completion_evidence(job_id, &job_events),
                        },
                        Some(Arc::clone(&db)),
                    )
                    .await
            }
            JobState::Failed | JobState::Cancelled => {
                let detail = failure_detail(db.as_ref(), job_id, &job_events).await;
                let failure_code = if job_ctx.state == JobState::Cancelled {
                    "agent_job_cancelled"
                } else {
                    "agent_job_failed"
                };
                manager
                    .fail_attempt(
                        &task.task_id,
                        FailAttemptRequest {
                            attempt_id: attempt_id.clone(),
                            failure_code: failure_code.to_string(),
                            failure_detail: detail,
                            retryable: job_ctx.state != JobState::Cancelled,
                            error_category: Some(failure_code.to_string()),
                        },
                        Some(Arc::clone(&db)),
                    )
                    .await
            }
            JobState::Pending | JobState::InProgress | JobState::Stuck => continue,
        };

        match reconciled_task {
            Ok(updated) => {
                reconciled += 1;
                tracing::info!(
                    task_id = %updated.task_id,
                    job_id = %job_id,
                    status = updated.status.as_str(),
                    "Control-plane dispatcher reconciled task from agent job state"
                );
            }
            Err(error) => {
                tracing::warn!(
                    task_id = %task.task_id,
                    job_id = %job_id,
                    "Control-plane dispatcher failed to reconcile task: {}",
                    error.to_envelope().error.message
                );
            }
        }
    }

    reconciled
}

async fn latest_active_attempt_id(db: &dyn Database, task_id: &str) -> Option<String> {
    db.list_control_task_attempts(task_id)
        .await
        .ok()
        .and_then(|attempts| {
            attempts
                .into_iter()
                .filter(|attempt| {
                    attempt.status == crate::control_plane::ControlAttemptState::Started
                })
                .max_by_key(|attempt| attempt.attempt_index)
                .map(|attempt| attempt.attempt_id)
        })
}

fn completion_summary(
    task: &ControlTreeTaskRecord,
    job_id: Uuid,
    events: &[JobEventRecord],
) -> String {
    extract_latest_message(events)
        .or_else(|| extract_latest_result_message(events))
        .map(|text| truncate_chars(text.trim(), COMPLETION_SUMMARY_LIMIT))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("Completed agent job {} for {}", job_id, task.title))
}

fn completion_evidence(job_id: Uuid, events: &[JobEventRecord]) -> Value {
    let mut entry = serde_json::Map::new();
    entry.insert("kind".to_string(), Value::String("agent_job".to_string()));
    entry.insert("job_id".to_string(), Value::String(job_id.to_string()));

    if let Some(message) = extract_latest_message(events) {
        entry.insert(
            "assistant_message".to_string(),
            Value::String(truncate_chars(message.trim(), COMPLETION_SUMMARY_LIMIT)),
        );
    }
    if let Some(result) = extract_latest_result_payload(events) {
        entry.insert("result".to_string(), result);
    }

    Value::Array(vec![Value::Object(entry)])
}

async fn failure_detail(db: &dyn Database, job_id: Uuid, events: &[JobEventRecord]) -> String {
    if let Ok(Some(reason)) = db.get_agent_job_failure_reason(job_id).await {
        let trimmed = reason.trim();
        if !trimmed.is_empty() {
            return truncate_chars(trimmed, COMPLETION_SUMMARY_LIMIT);
        }
    }

    extract_latest_result_message(events)
        .or_else(|| extract_latest_message(events))
        .map(|text| truncate_chars(text.trim(), COMPLETION_SUMMARY_LIMIT))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("Agent job {job_id} failed without a recorded reason"))
}

fn extract_latest_message(events: &[JobEventRecord]) -> Option<String> {
    events.iter().rev().find_map(|event| {
        if event.event_type != "message" {
            return None;
        }
        event.data.get("content")?.as_str().map(ToOwned::to_owned)
    })
}

fn extract_latest_result_message(events: &[JobEventRecord]) -> Option<String> {
    events.iter().rev().find_map(|event| {
        if event.event_type != "result" {
            return None;
        }
        event.data.get("message")?.as_str().map(ToOwned::to_owned)
    })
}

fn extract_latest_result_payload(events: &[JobEventRecord]) -> Option<Value> {
    events
        .iter()
        .rev()
        .find(|event| event.event_type == "result")
        .map(|event| event.data.clone())
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }

    let mut out = input.chars().take(max_chars).collect::<String>();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    use crate::context::JobContext;
    use crate::control_plane::TaskIntent;
    use crate::testing::test_db;

    fn sample_intent(intent_id: &str, user_id: &str) -> TaskIntent {
        TaskIntent {
            schema_version: "v1".to_string(),
            intent_id: intent_id.to_string(),
            source_system: "chimera-core".to_string(),
            channel_id: Some("telegram".to_string()),
            external_thread_id: Some("thread-1".to_string()),
            user_id: user_id.to_string(),
            project_id: Some("arb".to_string()),
            session_id: Some("sess-1".to_string()),
            input_text: "请把这条消息转给 chimera-iceclaw 做后端承接，并返回 receipt".to_string(),
            attachments_ref: Value::Array(Vec::new()),
            interaction_summary: Some("control-plane handoff".to_string()),
            requested_goal: "抓取 https://example.com 并总结页面用途。".to_string(),
            requested_constraints: json!({}),
            priority_hint: Some("high".to_string()),
            risk_hint: None,
            requested_mode: Some("worker".to_string()),
            observed_at_utc: Utc::now(),
            observed_at_local: Some("2026-04-14T11:16:07+08:00".to_string()),
            timezone: "Asia/Shanghai".to_string(),
            node_id: Some("chimera-core-prod".to_string()),
        }
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn dispatcher_dispatches_queued_task_into_assignment_and_attempt() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-dispatch-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let dispatched =
            dispatch_pending_tasks_with_launcher(db.clone(), &manager, 8, |_task| async {
                Ok(Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap())
            })
            .await;

        assert_eq!(dispatched, 1);

        let task = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(task.status, ControlTaskState::Running);
        assert!(task.current_assignment_id.is_some());

        let assignments = db
            .list_control_task_assignments(&receipt.task_id)
            .await
            .unwrap();
        assert_eq!(assignments.len(), 1);
        assert_eq!(
            assignments[0].assignee_type,
            DISPATCHER_ASSIGNEE_TYPE_AGENT_JOB
        );
        assert_eq!(
            assignments[0].assignee_id,
            "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
        );

        let attempts = db
            .list_control_task_attempts(&receipt.task_id)
            .await
            .unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].status.as_str(), "started");
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn dispatcher_reconciles_completed_job_back_into_done_task() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-dispatch-2", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let job_id = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb").unwrap();
        let db_for_launch = db.clone();
        dispatch_pending_tasks_with_launcher(db.clone(), &manager, 8, move |_task| {
            let db = db_for_launch.clone();
            async move {
                let mut ctx = JobContext::with_user(
                    "alice",
                    "control task",
                    "抓取 https://example.com 并总结页面用途。",
                );
                ctx.job_id = job_id;
                ctx.state = JobState::Completed;
                ctx.started_at = Some(Utc::now());
                ctx.completed_at = Some(Utc::now());
                db.save_job(&ctx).await.unwrap();
                db.save_job_event(
                    job_id,
                    "message",
                    &json!({"content": "example.com 是文档示例保留域名，不应直接用于生产操作。"}),
                )
                .await
                .unwrap();
                Ok(job_id)
            }
        })
        .await;

        let reconciled = reconcile_running_tasks(db.clone(), &manager, 8).await;
        assert_eq!(reconciled, 1);

        let task = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(task.status, ControlTaskState::Done);
        assert!(
            task.summary
                .unwrap_or_default()
                .contains("example.com 是文档示例保留域名")
        );
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn dispatcher_reconciles_failed_job_back_into_failed_task() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-dispatch-3", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let job_id = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc").unwrap();
        let db_for_launch = db.clone();
        dispatch_pending_tasks_with_launcher(db.clone(), &manager, 8, move |_task| {
            let db = db_for_launch.clone();
            async move {
                let mut ctx = JobContext::with_user("alice", "control task", "会失败的任务");
                ctx.job_id = job_id;
                ctx.state = JobState::Failed;
                ctx.started_at = Some(Utc::now());
                ctx.completed_at = Some(Utc::now());
                db.save_job(&ctx).await.unwrap();
                db.update_job_status(job_id, JobState::Failed, Some("network timeout"))
                    .await
                    .unwrap();
                Ok(job_id)
            }
        })
        .await;

        let reconciled = reconcile_running_tasks(db.clone(), &manager, 8).await;
        assert_eq!(reconciled, 1);

        let task = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(task.status, ControlTaskState::Failed);
        assert!(
            task.last_error
                .unwrap_or_default()
                .contains("network timeout")
        );
    }
}
