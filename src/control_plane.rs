use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::Database;

const CONTROL_PLANE_SCHEMA_VERSION: &str = "v1";
const CONTROL_PLANE_ACCEPTED_BY: &str = "chimera-iceclaw.control-plane";
const CONTROL_PLANE_STATUS_ACCEPTED: &str = "accepted";
const CONTROL_PLANE_QUEUE_ACCEPTED: &str = "accepted";
const CONTROL_PLANE_NEXT_ACTION_DISPATCH_PENDING: &str = "dispatch_pending";
const CONTROL_PLANE_TARGET_RUNTIME: &str = "runtime_bridge";
const CONTROL_PLANE_EVENT_ACCEPTED: &str = "task.accepted";
const CONTROL_PLANE_PRODUCER_TYPE: &str = "control_plane";
const CONTROL_TASK_TREE_EVENT_CHILD_CREATED: &str = "task.child_created";
const CONTROL_TASK_TREE_EVENT_ASSIGNMENT_CLAIMED: &str = "task.assignment_claimed";
const CONTROL_TASK_TREE_EVENT_ATTEMPT_STARTED: &str = "task.attempt_started";
const CONTROL_TASK_TREE_EVENT_COMPLETED: &str = "task.completed";
const CONTROL_TASK_TREE_EVENT_FAILED: &str = "task.failed";
const CONTROL_TASK_TREE_EVENT_RETRIED: &str = "task.retried";
const CONTROL_TASK_TREE_EVENT_SUSPENDED: &str = "task.suspended";
const CONTROL_TASK_TREE_EVENT_RESUMED: &str = "task.resumed";
const CONTROL_TASK_TREE_EVENT_CANCELLED: &str = "task.cancelled";
const CONTROL_TASK_TREE_EVENT_ROLLUP_UPDATED: &str = "task.rollup_updated";
const CONTROL_TASK_TREE_EVENT_READINESS_BLOCKED: &str = "task.readiness_blocked";
const CONTROL_TASK_TREE_EVENT_FINAL_SUMMARY: &str = "task.final_summary";

const DEFAULT_RETRY_MAX_ATTEMPTS: u32 = 3;

fn default_schema_version() -> String {
    CONTROL_PLANE_SCHEMA_VERSION.to_string()
}

fn empty_array() -> Value {
    Value::Array(Vec::new())
}

fn empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlPlaneErrorDetail {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlPlaneErrorEnvelope {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub error: ControlPlaneErrorDetail,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ControlPlaneResponseError {
    http_status: u16,
    code: String,
    message: String,
    intent_id: Option<String>,
    task_id: Option<String>,
}

impl ControlPlaneResponseError {
    pub(crate) fn new(
        http_status: u16,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            http_status,
            code: code.into(),
            message: message.into(),
            intent_id: None,
            task_id: None,
        }
    }

    pub(crate) fn with_intent_id(mut self, intent_id: impl Into<String>) -> Self {
        self.intent_id = Some(intent_id.into());
        self
    }

    pub(crate) fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    pub fn http_status(&self) -> u16 {
        self.http_status
    }

    pub fn to_envelope(&self) -> ControlPlaneErrorEnvelope {
        ControlPlaneErrorEnvelope {
            schema_version: default_schema_version(),
            error: ControlPlaneErrorDetail {
                code: self.code.clone(),
                message: self.message.clone(),
            },
            intent_id: self.intent_id.clone(),
            task_id: self.task_id.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskIntent {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub intent_id: String,
    pub source_system: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub external_thread_id: Option<String>,
    pub user_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    pub input_text: String,
    #[serde(default = "empty_array")]
    pub attachments_ref: Value,
    #[serde(default)]
    pub interaction_summary: Option<String>,
    pub requested_goal: String,
    #[serde(default = "empty_object")]
    pub requested_constraints: Value,
    #[serde(default)]
    pub priority_hint: Option<String>,
    #[serde(default)]
    pub risk_hint: Option<String>,
    #[serde(default)]
    pub requested_mode: Option<String>,
    pub observed_at_utc: DateTime<Utc>,
    #[serde(default)]
    pub observed_at_local: Option<String>,
    pub timezone: String,
    #[serde(default)]
    pub node_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskReceipt {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub receipt_id: String,
    pub intent_id: String,
    pub task_id: String,
    pub root_task_id: String,
    pub status: String,
    pub accepted_by: String,
    pub accepted_at_utc: DateTime<Utc>,
    pub queue_state: String,
    pub next_action: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchRequest {
    pub dispatch_id: String,
    pub task_id: String,
    #[serde(default)]
    pub assignment_id: Option<String>,
    pub target_runtime: String,
    #[serde(default)]
    pub target_role: Option<String>,
    pub goal: String,
    #[serde(default = "empty_object")]
    pub constraints: Value,
    #[serde(default = "empty_object")]
    pub context_ref: Value,
    #[serde(default = "empty_array")]
    pub artifact_inputs: Value,
    #[serde(default)]
    pub allowed_capabilities: Vec<String>,
    #[serde(default = "empty_object")]
    pub approval_context: Value,
    #[serde(default)]
    pub sandbox_profile: Option<String>,
    #[serde(default)]
    pub secret_scope_ref: Option<String>,
    #[serde(default)]
    pub expected_outputs: Vec<String>,
    #[serde(default)]
    pub deadline: Option<DateTime<Utc>>,
    pub attempt: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionResult {
    pub result_id: String,
    pub task_id: String,
    #[serde(default)]
    pub assignment_id: Option<String>,
    pub status: String,
    pub summary: String,
    #[serde(default = "empty_array")]
    pub artifact_refs: Value,
    #[serde(default = "empty_array")]
    pub evidence_refs: Value,
    #[serde(default)]
    pub suggested_next_actions: Vec<String>,
    #[serde(default)]
    pub completed_at_utc: Option<DateTime<Utc>>,
    pub producer_type: String,
    pub producer_id: String,
    pub attempt: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlTaskRecord {
    pub receipt_id: String,
    pub intent_id: String,
    pub task_id: String,
    pub root_task_id: String,
    pub source_system: String,
    pub channel_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub user_id: String,
    pub project_id: Option<String>,
    pub session_id: Option<String>,
    pub input_text: String,
    pub attachments_ref: Value,
    pub interaction_summary: Option<String>,
    pub requested_goal: String,
    pub requested_constraints: Value,
    pub priority_hint: Option<String>,
    pub risk_hint: Option<String>,
    pub requested_mode: Option<String>,
    pub observed_at_utc: DateTime<Utc>,
    pub observed_at_local: Option<String>,
    pub timezone: String,
    pub node_id: Option<String>,
    pub status: String,
    pub accepted_by: String,
    pub accepted_at_utc: DateTime<Utc>,
    pub queue_state: String,
    pub next_action: String,
    pub summary: String,
    pub intent_payload: Value,
    pub intent_payload_hash: String,
    pub dispatch_request: DispatchRequest,
    pub latest_execution_result: Option<ExecutionResult>,
}

impl ControlTaskRecord {
    pub fn to_receipt(&self) -> TaskReceipt {
        TaskReceipt {
            schema_version: default_schema_version(),
            receipt_id: self.receipt_id.clone(),
            intent_id: self.intent_id.clone(),
            task_id: self.task_id.clone(),
            root_task_id: self.root_task_id.clone(),
            status: self.status.clone(),
            accepted_by: self.accepted_by.clone(),
            accepted_at_utc: self.accepted_at_utc,
            queue_state: self.queue_state.clone(),
            next_action: self.next_action.clone(),
            summary: self.summary.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskEventRecord {
    pub event_id: String,
    pub parent_event_id: Option<String>,
    pub task_id: String,
    pub event_type: String,
    pub producer_type: String,
    pub producer_id: String,
    pub seq: i64,
    pub attempt: i32,
    pub causation_id: Option<String>,
    pub correlation_id: Option<String>,
    pub observed_at_utc: DateTime<Utc>,
    pub observed_at_local: Option<String>,
    pub timezone: String,
    pub node_id: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControlTaskState {
    Queued,
    Running,
    Waiting,
    Suspended,
    Done,
    Failed,
    Cancelled,
}

impl ControlTaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Suspended => "suspended",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "waiting" => Some(Self::Waiting),
            "suspended" => Some(Self::Suspended),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControlAssignmentStatus {
    Claimed,
    Released,
}

impl ControlAssignmentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claimed => "claimed",
            Self::Released => "released",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "claimed" => Some(Self::Claimed),
            "released" => Some(Self::Released),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControlAttemptState {
    Started,
    Succeeded,
    Failed,
    Aborted,
}

impl ControlAttemptState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Aborted => "aborted",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "started" => Some(Self::Started),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "aborted" => Some(Self::Aborted),
            _ => None,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Aborted)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityReadiness {
    Effective,
    Degraded,
    Unavailable,
    Disabled,
    Denied,
    Unchecked,
}

impl CapabilityReadiness {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Effective => "effective",
            Self::Degraded => "degraded",
            Self::Unavailable => "unavailable",
            Self::Disabled => "disabled",
            Self::Denied => "denied",
            Self::Unchecked => "unchecked",
        }
    }

    pub fn is_blocking(self) -> bool {
        matches!(self, Self::Unavailable | Self::Disabled | Self::Denied)
    }
}

impl From<crate::skills::host_ingestion::Readiness> for CapabilityReadiness {
    fn from(value: crate::skills::host_ingestion::Readiness) -> Self {
        match value {
            crate::skills::host_ingestion::Readiness::Effective => Self::Effective,
            crate::skills::host_ingestion::Readiness::Degraded => Self::Degraded,
            crate::skills::host_ingestion::Readiness::Unavailable => Self::Unavailable,
            crate::skills::host_ingestion::Readiness::Disabled => Self::Disabled,
            crate::skills::host_ingestion::Readiness::Denied => Self::Denied,
            crate::skills::host_ingestion::Readiness::Unchecked => Self::Unchecked,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityReadinessSnapshot {
    pub capability_id: String,
    pub readiness: CapabilityReadiness,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_hint: Option<String>,
    pub checked_at_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControlTerminalCategory {
    Succeeded,
    FailedNonRetryable,
    FailedRetryExhausted,
    CancelledByUser,
    SuspendedByUser,
    WaitingForDependency,
    EscalatedForHuman,
}

impl ControlTerminalCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::FailedNonRetryable => "failed_non_retryable",
            Self::FailedRetryExhausted => "failed_retry_exhausted",
            Self::CancelledByUser => "cancelled_by_user",
            Self::SuspendedByUser => "suspended_by_user",
            Self::WaitingForDependency => "waiting_for_dependency",
            Self::EscalatedForHuman => "escalated_for_human",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "succeeded" => Some(Self::Succeeded),
            "failed_non_retryable" => Some(Self::FailedNonRetryable),
            "failed_retry_exhausted" => Some(Self::FailedRetryExhausted),
            "cancelled_by_user" => Some(Self::CancelledByUser),
            "suspended_by_user" => Some(Self::SuspendedByUser),
            "waiting_for_dependency" => Some(Self::WaitingForDependency),
            "escalated_for_human" => Some(Self::EscalatedForHuman),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    #[serde(default)]
    pub retryable_error_categories: Vec<String>,
    #[serde(default)]
    pub backoff_hint: Option<String>,
    #[serde(default)]
    pub fallback_owner: Option<String>,
    #[serde(default)]
    pub fallback_capability: Option<String>,
    #[serde(default)]
    pub human_intervention_after_attempts: Option<u32>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: DEFAULT_RETRY_MAX_ATTEMPTS,
            retryable_error_categories: vec![
                "transient".to_string(),
                "network".to_string(),
                "timeout".to_string(),
                "agent_job_failed".to_string(),
            ],
            backoff_hint: Some("linear".to_string()),
            fallback_owner: None,
            fallback_capability: None,
            human_intervention_after_attempts: Some(DEFAULT_RETRY_MAX_ATTEMPTS),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlFinalSummary {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub root_task_id: String,
    pub root_goal: String,
    pub final_state: String,
    pub terminal_reason: Option<String>,
    pub completed_subtasks: Vec<String>,
    pub failed_subtasks: Vec<String>,
    pub skipped_subtasks: Vec<String>,
    pub retries_performed: u32,
    pub readiness_problems: Vec<CapabilityReadinessSnapshot>,
    pub evidence_refs: Value,
    pub evidence_sufficient: bool,
    pub remaining_manual_action: Option<String>,
    pub generated_at_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlTreeTaskRecord {
    pub task_id: String,
    pub root_task_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub goal: String,
    pub status: ControlTaskState,
    pub priority: Option<String>,
    pub requested_mode: Option<String>,
    pub source_system: String,
    pub channel_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub user_id: String,
    pub project_id: Option<String>,
    pub session_id: Option<String>,
    pub node_id: Option<String>,
    pub created_at_utc: DateTime<Utc>,
    pub updated_at_utc: DateTime<Utc>,
    pub started_at_utc: Option<DateTime<Utc>>,
    pub completed_at_utc: Option<DateTime<Utc>>,
    pub cancelled_at_utc: Option<DateTime<Utc>>,
    pub suspended_at_utc: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub summary: Option<String>,
    pub retry_count: i32,
    pub current_assignment_id: Option<String>,
    pub is_required: bool,
    pub source_trace_id: Option<String>,
    pub normalized_goal: String,
    pub accepted_mode: Option<String>,
    pub required_capabilities: Vec<String>,
    pub latest_attempt_id: Option<String>,
    pub terminal_category: Option<ControlTerminalCategory>,
    pub terminal_reason: Option<String>,
    pub retry_policy: RetryPolicy,
    pub final_evidence_json: Value,
    pub final_summary_json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlTaskAssignmentRecord {
    pub assignment_id: String,
    pub task_id: String,
    pub assignee_type: String,
    pub assignee_id: String,
    pub status: ControlAssignmentStatus,
    pub claimed_at_utc: Option<DateTime<Utc>>,
    pub released_at_utc: Option<DateTime<Utc>>,
    pub created_at_utc: DateTime<Utc>,
    pub updated_at_utc: DateTime<Utc>,
    pub required_capabilities: Vec<String>,
    pub readiness_snapshot_json: Value,
    pub retry_policy: RetryPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlTaskAttemptRecord {
    pub attempt_id: String,
    pub task_id: String,
    pub assignment_id: Option<String>,
    pub attempt_index: i32,
    pub status: ControlAttemptState,
    pub started_at_utc: DateTime<Utc>,
    pub completed_at_utc: Option<DateTime<Utc>>,
    pub failure_code: Option<String>,
    pub failure_detail: Option<String>,
    pub retryable: bool,
    pub artifacts_json: Value,
    pub evidence_json: Value,
    pub created_at_utc: DateTime<Utc>,
    pub updated_at_utc: DateTime<Utc>,
    pub terminal_category: Option<ControlTerminalCategory>,
    pub recovery_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlTaskTreeEventRecord {
    pub event_id: String,
    pub root_task_id: String,
    pub task_id: String,
    pub assignment_id: Option<String>,
    pub attempt_id: Option<String>,
    pub event_type: String,
    pub from_state: Option<String>,
    pub to_state: Option<String>,
    pub payload: Value,
    pub created_at_utc: DateTime<Utc>,
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlTaskTreeSnapshot {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub root_task_id: String,
    pub focus_task_id: String,
    pub tasks: Vec<ControlTreeTaskRecord>,
    pub assignments: Vec<ControlTaskAssignmentRecord>,
    pub attempts: Vec<ControlTaskAttemptRecord>,
    pub events: Vec<ControlTaskTreeEventRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_summary: Option<ControlFinalSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateChildTaskRequest {
    pub goal: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub requested_mode: Option<String>,
    #[serde(default = "default_true")]
    pub is_required: bool,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub retry_policy: Option<RetryPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimTaskRequest {
    pub assignee_type: String,
    pub assignee_id: String,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub readiness_snapshots: Vec<CapabilityReadinessSnapshot>,
    #[serde(default)]
    pub retry_policy: Option<RetryPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartAttemptRequest {
    #[serde(default)]
    pub assignment_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppendTaskEventRequest {
    pub event_type: String,
    #[serde(default)]
    pub attempt_id: Option<String>,
    #[serde(default)]
    pub assignment_id: Option<String>,
    #[serde(default = "empty_object")]
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteTaskRequest {
    pub summary: String,
    #[serde(default)]
    pub attempt_id: Option<String>,
    #[serde(default = "empty_array")]
    pub artifacts_json: Value,
    #[serde(default = "empty_array")]
    pub evidence_json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailAttemptRequest {
    pub attempt_id: String,
    pub failure_code: String,
    pub failure_detail: String,
    #[serde(default = "default_true")]
    pub retryable: bool,
    #[serde(default)]
    pub error_category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RetryTaskRequest {
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SuspendTaskRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResumeTaskRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CancelTaskRequest {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub propagate_to_children: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone)]
pub enum ControlTaskAcceptance {
    Inserted(ControlTaskRecord),
    Existing(ControlTaskRecord),
    Conflict(ControlTaskRecord),
}

#[derive(Debug, Default, Clone)]
pub struct ControlPlaneManager;

impl ControlPlaneManager {
    pub async fn accept_task_intent(
        &self,
        intent: TaskIntent,
        authenticated_user_id: &str,
        store: Option<Arc<dyn Database>>,
    ) -> Result<TaskReceipt, ControlPlaneResponseError> {
        validate_intent(&intent, authenticated_user_id)?;

        let Some(store) = store else {
            return Err(ControlPlaneResponseError::new(
                503,
                "control_store_unavailable",
                "Database store is required for control-plane acceptance",
            )
            .with_intent_id(intent.intent_id));
        };

        let intent_payload = canonical_json_value(serde_json::to_value(&intent).map_err(|e| {
            ControlPlaneResponseError::new(
                500,
                "control_intent_serialize_failed",
                format!("Failed to serialize task intent: {e}"),
            )
            .with_intent_id(intent.intent_id.clone())
        })?);
        let intent_payload_hash = hash_json_value(&intent_payload);
        let accepted_at_utc = truncate_to_millis(Utc::now());
        let task_id = Uuid::new_v4().to_string();
        let record = ControlTaskRecord {
            receipt_id: Uuid::new_v4().to_string(),
            intent_id: intent.intent_id.clone(),
            task_id: task_id.clone(),
            root_task_id: task_id.clone(),
            source_system: intent.source_system.clone(),
            channel_id: intent.channel_id.clone(),
            external_thread_id: intent.external_thread_id.clone(),
            user_id: intent.user_id.clone(),
            project_id: intent.project_id.clone(),
            session_id: intent.session_id.clone(),
            input_text: intent.input_text.clone(),
            attachments_ref: intent.attachments_ref.clone(),
            interaction_summary: intent.interaction_summary.clone(),
            requested_goal: intent.requested_goal.clone(),
            requested_constraints: intent.requested_constraints.clone(),
            priority_hint: intent.priority_hint.clone(),
            risk_hint: intent.risk_hint.clone(),
            requested_mode: intent.requested_mode.clone(),
            observed_at_utc: intent.observed_at_utc,
            observed_at_local: intent.observed_at_local.clone(),
            timezone: intent.timezone.clone(),
            node_id: intent.node_id.clone(),
            status: CONTROL_PLANE_STATUS_ACCEPTED.to_string(),
            accepted_by: CONTROL_PLANE_ACCEPTED_BY.to_string(),
            accepted_at_utc,
            queue_state: CONTROL_PLANE_QUEUE_ACCEPTED.to_string(),
            next_action: CONTROL_PLANE_NEXT_ACTION_DISPATCH_PENDING.to_string(),
            summary: build_summary(&intent.requested_goal),
            intent_payload,
            intent_payload_hash,
            dispatch_request: build_dispatch_request(&intent, &task_id),
            latest_execution_result: None,
        };
        let accepted_event = build_accepted_event(&record);
        let root_tree_task = build_root_tree_task(&record);
        let root_tree_event = build_tree_event(
            &root_tree_task,
            None,
            None,
            CONTROL_PLANE_EVENT_ACCEPTED,
            None,
            Some(ControlTaskState::Queued),
            serde_json::json!({
                "receipt_id": record.receipt_id,
                "intent_id": record.intent_id,
                "summary": record.summary,
            }),
        );

        match store
            .accept_control_task(&record, &accepted_event, &root_tree_task, &root_tree_event)
            .await
            .map_err(|e| {
                ControlPlaneResponseError::new(
                    500,
                    "control_store_write_failed",
                    format!("Failed to persist control task: {e}"),
                )
                .with_intent_id(intent.intent_id.clone())
            })? {
            ControlTaskAcceptance::Inserted(record) | ControlTaskAcceptance::Existing(record) => {
                Ok(record.to_receipt())
            }
            ControlTaskAcceptance::Conflict(record) => Err(ControlPlaneResponseError::new(
                409,
                "control_task_conflict",
                "Intent ID already exists with a different normalized payload",
            )
            .with_intent_id(record.intent_id)
            .with_task_id(record.task_id)),
        }
    }

    pub async fn create_child_task(
        &self,
        parent_task_id: &str,
        request: CreateChildTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(parent_task_id, "parent_task_id")?;
        require_non_empty(&request.goal, "goal")?;
        let store = require_store(store, None, Some(parent_task_id))?;
        let parent = load_task(&*store, parent_task_id).await?;
        ensure_task_not_terminal(&parent)?;

        let now = truncate_to_millis(Utc::now());
        let goal = request.goal;
        let requested_mode = request.requested_mode;
        let normalized_goal = goal.trim().to_string();
        let accepted_mode = requested_mode.clone().or(parent.accepted_mode.clone());
        let task = ControlTreeTaskRecord {
            task_id: Uuid::new_v4().to_string(),
            root_task_id: parent.root_task_id.clone(),
            parent_task_id: Some(parent.task_id.clone()),
            title: build_tree_title(request.title.as_deref(), &goal),
            goal,
            status: ControlTaskState::Queued,
            priority: request.priority.or(parent.priority.clone()),
            requested_mode: requested_mode.or(parent.requested_mode.clone()),
            source_system: parent.source_system.clone(),
            channel_id: parent.channel_id.clone(),
            external_thread_id: parent.external_thread_id.clone(),
            user_id: parent.user_id.clone(),
            project_id: parent.project_id.clone(),
            session_id: parent.session_id.clone(),
            node_id: parent.node_id.clone(),
            created_at_utc: now,
            updated_at_utc: now,
            started_at_utc: None,
            completed_at_utc: None,
            cancelled_at_utc: None,
            suspended_at_utc: None,
            last_error: None,
            summary: None,
            retry_count: 0,
            current_assignment_id: None,
            is_required: request.is_required,
            source_trace_id: None,
            normalized_goal,
            accepted_mode,
            required_capabilities: request.required_capabilities,
            latest_attempt_id: None,
            terminal_category: None,
            terminal_reason: None,
            retry_policy: request.retry_policy.unwrap_or_default(),
            final_evidence_json: empty_array(),
            final_summary_json: empty_object(),
        };
        let event = build_tree_event(
            &task,
            None,
            None,
            CONTROL_TASK_TREE_EVENT_CHILD_CREATED,
            None,
            Some(ControlTaskState::Queued),
            serde_json::json!({
                "parent_task_id": parent.task_id,
                "is_required": task.is_required,
                "required_capabilities": task.required_capabilities,
            }),
        );
        store
            .insert_control_tree_task(&task, &event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_create_failed",
                    "Failed to persist child task",
                    None,
                    Some(parent_task_id),
                )
            })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        Ok(task)
    }

    pub async fn claim_task(
        &self,
        task_id: &str,
        request: ClaimTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTaskAssignmentRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        require_non_empty(&request.assignee_type, "assignee_type")?;
        require_non_empty(&request.assignee_id, "assignee_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        ensure_task_not_terminal(&task)?;

        let assignments = store
            .list_control_task_assignments(task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to load task assignments",
                    None,
                    Some(task_id),
                )
            })?;
        if let Some(existing) = assignments.into_iter().find(|assignment| {
            assignment.assignee_type == request.assignee_type
                && assignment.assignee_id == request.assignee_id
                && assignment.status == ControlAssignmentStatus::Claimed
        }) {
            return Ok(existing);
        }

        let now = truncate_to_millis(Utc::now());
        let required_capabilities = if request.required_capabilities.is_empty() {
            task.required_capabilities.clone()
        } else {
            request.required_capabilities
        };
        let readiness_snapshots =
            normalize_readiness_snapshots(&required_capabilities, request.readiness_snapshots, now);
        let retry_policy = request
            .retry_policy
            .unwrap_or_else(|| task.retry_policy.clone());

        let assignment = ControlTaskAssignmentRecord {
            assignment_id: Uuid::new_v4().to_string(),
            task_id: task.task_id.clone(),
            assignee_type: request.assignee_type,
            assignee_id: request.assignee_id,
            status: ControlAssignmentStatus::Claimed,
            claimed_at_utc: Some(now),
            released_at_utc: None,
            created_at_utc: now,
            updated_at_utc: now,
            required_capabilities: required_capabilities.clone(),
            readiness_snapshot_json: serde_json::json!(readiness_snapshots),
            retry_policy: retry_policy.clone(),
        };
        let event = build_tree_event(
            &task,
            Some(&assignment.assignment_id),
            None,
            CONTROL_TASK_TREE_EVENT_ASSIGNMENT_CLAIMED,
            None,
            None,
            serde_json::json!({
                "assignee_type": assignment.assignee_type,
                "assignee_id": assignment.assignee_id,
                "required_capabilities": assignment.required_capabilities,
                "readiness_snapshots": assignment.readiness_snapshot_json,
                "retry_policy": assignment.retry_policy,
            }),
        );
        store
            .insert_control_task_assignment(&assignment, &event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_assignment_failed",
                    "Failed to persist task assignment",
                    None,
                    Some(task_id),
                )
            })?;
        task.current_assignment_id = Some(assignment.assignment_id.clone());
        task.required_capabilities = required_capabilities;
        task.retry_policy = retry_policy;
        task.updated_at_utc = now;
        if readiness_has_blocker(&readiness_snapshots) {
            task.status = ControlTaskState::Waiting;
            task.terminal_category = Some(ControlTerminalCategory::WaitingForDependency);
            task.terminal_reason = Some(readiness_blocked_reason(&readiness_snapshots));
            task.summary = task.terminal_reason.clone();
            let blocked_event = build_tree_event(
                &task,
                Some(&assignment.assignment_id),
                None,
                CONTROL_TASK_TREE_EVENT_READINESS_BLOCKED,
                None,
                Some(ControlTaskState::Waiting),
                serde_json::json!({
                    "readiness_snapshots": readiness_snapshots,
                    "terminal_reason": task.terminal_reason,
                }),
            );
            store
                .append_control_task_tree_event(&blocked_event)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_assignment_failed",
                        "Failed to persist readiness gate event",
                        None,
                        Some(task_id),
                    )
                })?;
        }
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_assignment_failed",
                "Failed to update task after assignment claim",
                None,
                Some(task_id),
            )
        })?;
        Ok(assignment)
    }

    pub async fn start_attempt(
        &self,
        task_id: &str,
        request: StartAttemptRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTaskAttemptRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        ensure_task_not_terminal(&task)?;
        if task.status == ControlTaskState::Suspended {
            return Err(ControlPlaneResponseError::new(
                409,
                "control_task_suspended",
                "Suspended task must be resumed before starting a new attempt",
            )
            .with_task_id(task_id.to_string()));
        }
        if task.status == ControlTaskState::Waiting
            && task.terminal_category == Some(ControlTerminalCategory::WaitingForDependency)
        {
            return Err(ControlPlaneResponseError::new(
                409,
                "control_task_waiting_for_dependency",
                "Task is waiting for capability readiness; retry or re-check readiness before starting an attempt",
            )
            .with_task_id(task_id.to_string()));
        }

        let attempts = store
            .list_control_task_attempts(task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to load task attempts",
                    None,
                    Some(task_id),
                )
            })?;
        if let Some(existing) = attempts
            .iter()
            .find(|attempt| !attempt.status.is_terminal())
            .cloned()
        {
            return Ok(existing);
        }

        let now = truncate_to_millis(Utc::now());
        let attempt = ControlTaskAttemptRecord {
            attempt_id: Uuid::new_v4().to_string(),
            task_id: task.task_id.clone(),
            assignment_id: request.assignment_id.or(task.current_assignment_id.clone()),
            attempt_index: attempts
                .iter()
                .map(|attempt| attempt.attempt_index)
                .max()
                .unwrap_or(0)
                + 1,
            status: ControlAttemptState::Started,
            started_at_utc: now,
            completed_at_utc: None,
            failure_code: None,
            failure_detail: None,
            retryable: true,
            artifacts_json: empty_array(),
            evidence_json: empty_array(),
            created_at_utc: now,
            updated_at_utc: now,
            terminal_category: None,
            recovery_action: None,
        };
        let previous_state = task.status;
        task.status = ControlTaskState::Running;
        task.updated_at_utc = now;
        task.started_at_utc.get_or_insert(now);
        task.suspended_at_utc = None;
        task.latest_attempt_id = Some(attempt.attempt_id.clone());
        task.terminal_category = None;
        task.terminal_reason = None;
        if let Some(assignment_id) = attempt.assignment_id.clone() {
            task.current_assignment_id = Some(assignment_id);
        }
        let event = build_tree_event(
            &task,
            attempt.assignment_id.as_deref(),
            Some(&attempt.attempt_id),
            CONTROL_TASK_TREE_EVENT_ATTEMPT_STARTED,
            Some(previous_state),
            Some(ControlTaskState::Running),
            serde_json::json!({
                "attempt_index": attempt.attempt_index,
            }),
        );
        store
            .insert_control_task_attempt(&attempt, &event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_attempt_failed",
                    "Failed to persist task attempt",
                    None,
                    Some(task_id),
                )
            })?;
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_attempt_failed",
                "Failed to update task after starting attempt",
                None,
                Some(task_id),
            )
        })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        Ok(attempt)
    }

    pub async fn append_event(
        &self,
        task_id: &str,
        request: AppendTaskEventRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTaskTreeEventRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        require_non_empty(&request.event_type, "event_type")?;
        let store = require_store(store, None, Some(task_id))?;
        let task = load_task(&*store, task_id).await?;
        let event = build_tree_event(
            &task,
            request.assignment_id.as_deref(),
            request.attempt_id.as_deref(),
            &request.event_type,
            None,
            None,
            request.payload,
        );
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_event_failed",
                    "Failed to persist task event",
                    None,
                    Some(task_id),
                )
            })?;
        Ok(event)
    }

    pub async fn complete_task(
        &self,
        task_id: &str,
        request: CompleteTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        require_non_empty(&request.summary, "summary")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        if task.status == ControlTaskState::Done {
            return self
                .finish_completed_task(task, None, &request, store.clone())
                .await;
        }
        ensure_task_not_cancelled(&task)?;

        let now = truncate_to_millis(Utc::now());
        mark_attempt_completed(&*store, task_id, &request, now).await?;
        maybe_release_current_assignment(&*store, &task, now).await?;
        let previous_state = task.status;
        task.status = ControlTaskState::Done;
        task.summary = Some(request.summary.clone());
        task.last_error = None;
        task.completed_at_utc = Some(now);
        task.cancelled_at_utc = None;
        task.suspended_at_utc = None;
        task.updated_at_utc = now;
        task.current_assignment_id = None;
        task.terminal_category = Some(ControlTerminalCategory::Succeeded);
        task.terminal_reason = Some(request.summary.clone());
        task.final_evidence_json = request.evidence_json.clone();
        let event = build_tree_event(
            &task,
            None,
            request.attempt_id.as_deref(),
            CONTROL_TASK_TREE_EVENT_COMPLETED,
            Some(previous_state),
            Some(ControlTaskState::Done),
            serde_json::json!({
                "summary": request.summary,
                "terminal_category": ControlTerminalCategory::Succeeded.as_str(),
                "evidence_json": request.evidence_json,
            }),
        );
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_complete_failed",
                "Failed to update completed task",
                None,
                Some(task_id),
            )
        })?;
        self.finish_completed_task(task, Some(event), &request, store.clone())
            .await
    }

    pub async fn fail_attempt(
        &self,
        task_id: &str,
        request: FailAttemptRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        require_non_empty(&request.attempt_id, "attempt_id")?;
        require_non_empty(&request.failure_code, "failure_code")?;
        require_non_empty(&request.failure_detail, "failure_detail")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        ensure_task_not_cancelled(&task)?;
        let now = truncate_to_millis(Utc::now());
        let mut attempt = load_attempt(&*store, task_id, &request.attempt_id).await?;
        if attempt.status != ControlAttemptState::Failed {
            attempt.status = ControlAttemptState::Failed;
            attempt.completed_at_utc = Some(now);
            attempt.failure_code = Some(request.failure_code.clone());
            attempt.failure_detail = Some(request.failure_detail.clone());
            attempt.retryable = request.retryable;
            attempt.terminal_category = Some(classify_failed_attempt(
                &request.failure_code,
                request.error_category.as_deref(),
                request.retryable,
                task.retry_count,
                &task.retry_policy,
            ));
            attempt.recovery_action =
                recovery_action_for_attempt(attempt.terminal_category, &task.retry_policy);
            attempt.updated_at_utc = now;
            store
                .update_control_task_attempt(&attempt)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_fail_failed",
                        "Failed to update failed attempt",
                        None,
                        Some(task_id),
                    )
                })?;
        }
        maybe_release_current_assignment(&*store, &task, now).await?;
        let previous_state = task.status;
        task.status = ControlTaskState::Failed;
        task.last_error = Some(format!(
            "{}: {}",
            request.failure_code, request.failure_detail
        ));
        task.summary = Some(format!("Task failed: {}", request.failure_detail));
        task.terminal_category = attempt.terminal_category;
        task.terminal_reason = task.last_error.clone();
        task.completed_at_utc = None;
        task.updated_at_utc = now;
        task.current_assignment_id = None;
        let event = build_tree_event(
            &task,
            attempt.assignment_id.as_deref(),
            Some(&attempt.attempt_id),
            CONTROL_TASK_TREE_EVENT_FAILED,
            Some(previous_state),
            Some(ControlTaskState::Failed),
            serde_json::json!({
                "failure_code": request.failure_code,
                "failure_detail": request.failure_detail,
                "retryable": request.retryable,
                "error_category": request.error_category,
                "terminal_category": task.terminal_category.map(|category| category.as_str()),
                "recovery_action": attempt.recovery_action,
            }),
        );
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_fail_failed",
                "Failed to update failed task",
                None,
                Some(task_id),
            )
        })?;
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_fail_failed",
                    "Failed to persist failure event",
                    None,
                    Some(task_id),
                )
            })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        load_task(&*store, task_id).await
    }

    pub async fn retry_task(
        &self,
        task_id: &str,
        request: RetryTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        if task.status == ControlTaskState::Queued {
            return Ok(task);
        }
        if task.status != ControlTaskState::Failed && task.status != ControlTaskState::Cancelled {
            return Err(ControlPlaneResponseError::new(
                409,
                "control_task_retry_invalid",
                "Only failed or cancelled tasks can be retried",
            )
            .with_task_id(task_id.to_string()));
        }

        let now = truncate_to_millis(Utc::now());
        let previous_state = task.status;
        task.status = ControlTaskState::Queued;
        task.retry_count += 1;
        task.last_error = None;
        task.summary = request.summary.or(Some("Retry requested".to_string()));
        task.terminal_category = None;
        task.terminal_reason = None;
        task.updated_at_utc = now;
        task.completed_at_utc = None;
        task.cancelled_at_utc = None;
        task.suspended_at_utc = None;
        task.current_assignment_id = None;
        let event = build_tree_event(
            &task,
            None,
            None,
            CONTROL_TASK_TREE_EVENT_RETRIED,
            Some(previous_state),
            Some(ControlTaskState::Queued),
            serde_json::json!({
                "retry_count": task.retry_count,
                "retry_policy": task.retry_policy,
            }),
        );
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_retry_failed",
                "Failed to update retried task",
                None,
                Some(task_id),
            )
        })?;
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_retry_failed",
                    "Failed to persist retry event",
                    None,
                    Some(task_id),
                )
            })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        load_task(&*store, task_id).await
    }

    pub async fn suspend_task(
        &self,
        task_id: &str,
        request: SuspendTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        ensure_task_not_terminal(&task)?;
        if task.status == ControlTaskState::Suspended {
            return Ok(task);
        }

        let now = truncate_to_millis(Utc::now());
        let previous_state = task.status;
        task.status = ControlTaskState::Suspended;
        task.suspended_at_utc = Some(now);
        task.updated_at_utc = now;
        task.terminal_category = Some(ControlTerminalCategory::SuspendedByUser);
        task.terminal_reason = request
            .reason
            .clone()
            .or_else(|| Some("Task suspended by user".to_string()));
        let event = build_tree_event(
            &task,
            task.current_assignment_id.as_deref(),
            None,
            CONTROL_TASK_TREE_EVENT_SUSPENDED,
            Some(previous_state),
            Some(ControlTaskState::Suspended),
            serde_json::json!({
                "reason": request.reason,
                "terminal_category": ControlTerminalCategory::SuspendedByUser.as_str(),
            }),
        );
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_suspend_failed",
                "Failed to update suspended task",
                None,
                Some(task_id),
            )
        })?;
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_suspend_failed",
                    "Failed to persist suspend event",
                    None,
                    Some(task_id),
                )
            })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        load_task(&*store, task_id).await
    }

    pub async fn resume_task(
        &self,
        task_id: &str,
        request: ResumeTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let mut task = load_task(&*store, task_id).await?;
        if task.status != ControlTaskState::Suspended {
            return Ok(task);
        }

        let now = truncate_to_millis(Utc::now());
        task.status = ControlTaskState::Queued;
        task.suspended_at_utc = None;
        task.updated_at_utc = now;
        task.terminal_category = None;
        task.terminal_reason = None;
        let event = build_tree_event(
            &task,
            task.current_assignment_id.as_deref(),
            None,
            CONTROL_TASK_TREE_EVENT_RESUMED,
            Some(ControlTaskState::Suspended),
            Some(ControlTaskState::Queued),
            serde_json::json!({
                "reason": request.reason,
            }),
        );
        store.update_control_tree_task(&task).await.map_err(|e| {
            store_error(
                e,
                "control_tree_resume_failed",
                "Failed to update resumed task",
                None,
                Some(task_id),
            )
        })?;
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_resume_failed",
                    "Failed to persist resume event",
                    None,
                    Some(task_id),
                )
            })?;
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        load_task(&*store, task_id).await
    }

    pub async fn cancel_task(
        &self,
        task_id: &str,
        request: CancelTaskRequest,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTaskTreeSnapshot, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let focus_task = load_task(&*store, task_id).await?;
        let mut tasks = store
            .list_control_tree_tasks(&focus_task.root_task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to load task tree for cancellation",
                    None,
                    Some(task_id),
                )
            })?;
        let task_ids = collect_cancel_targets(&tasks, task_id, request.propagate_to_children);
        let now = truncate_to_millis(Utc::now());

        for task in tasks
            .iter_mut()
            .filter(|task| task_ids.contains(&task.task_id))
        {
            if task.status.is_terminal() {
                continue;
            }
            maybe_release_current_assignment(&*store, task, now).await?;
            maybe_abort_active_attempts(&*store, task, now, request.reason.as_deref()).await?;
            let previous_state = task.status;
            task.status = ControlTaskState::Cancelled;
            task.cancelled_at_utc = Some(now);
            task.updated_at_utc = now;
            task.current_assignment_id = None;
            task.summary = Some(
                request
                    .reason
                    .clone()
                    .unwrap_or_else(|| "Task cancelled".to_string()),
            );
            task.terminal_category = Some(ControlTerminalCategory::CancelledByUser);
            task.terminal_reason = task.summary.clone();
            store.update_control_tree_task(task).await.map_err(|e| {
                store_error(
                    e,
                    "control_tree_cancel_failed",
                    "Failed to update cancelled task",
                    None,
                    Some(task_id),
                )
            })?;
            let event = build_tree_event(
                task,
                None,
                None,
                CONTROL_TASK_TREE_EVENT_CANCELLED,
                Some(previous_state),
                Some(ControlTaskState::Cancelled),
                serde_json::json!({
                    "reason": request.reason,
                    "propagate_to_children": request.propagate_to_children,
                    "terminal_category": ControlTerminalCategory::CancelledByUser.as_str(),
                }),
            );
            store
                .append_control_task_tree_event(&event)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_cancel_failed",
                        "Failed to persist cancel event",
                        None,
                        Some(task_id),
                    )
                })?;
        }

        self.refresh_task_tree(&focus_task.root_task_id, store.clone())
            .await?;
        self.get_task_tree(task_id, Some(store)).await
    }

    pub async fn get_task_tree(
        &self,
        task_id: &str,
        store: Option<Arc<dyn Database>>,
    ) -> Result<ControlTaskTreeSnapshot, ControlPlaneResponseError> {
        require_non_empty(task_id, "task_id")?;
        let store = require_store(store, None, Some(task_id))?;
        let focus_task = load_task(&*store, task_id).await?;
        let mut tasks = store
            .list_control_tree_tasks(&focus_task.root_task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to load task tree",
                    None,
                    Some(task_id),
                )
            })?;
        tasks.sort_by(|left, right| {
            left.created_at_utc
                .cmp(&right.created_at_utc)
                .then(left.task_id.cmp(&right.task_id))
        });

        let mut assignments = Vec::new();
        let mut attempts = Vec::new();
        for task in &tasks {
            let mut task_assignments = store
                .list_control_task_assignments(&task.task_id)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_load_failed",
                        "Failed to load task assignments",
                        None,
                        Some(task_id),
                    )
                })?;
            let mut task_attempts = store
                .list_control_task_attempts(&task.task_id)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_load_failed",
                        "Failed to load task attempts",
                        None,
                        Some(task_id),
                    )
                })?;
            assignments.append(&mut task_assignments);
            attempts.append(&mut task_attempts);
        }
        assignments.sort_by(|left, right| {
            left.created_at_utc
                .cmp(&right.created_at_utc)
                .then(left.assignment_id.cmp(&right.assignment_id))
        });
        attempts.sort_by(|left, right| {
            left.attempt_index
                .cmp(&right.attempt_index)
                .then(left.attempt_id.cmp(&right.attempt_id))
        });
        let events = store
            .list_control_task_tree_events(&focus_task.root_task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to load task tree events",
                    None,
                    Some(task_id),
                )
            })?;
        let final_summary = final_summary_from_task(&tasks, &focus_task.root_task_id);
        Ok(ControlTaskTreeSnapshot {
            schema_version: default_schema_version(),
            root_task_id: focus_task.root_task_id,
            focus_task_id: focus_task.task_id,
            tasks,
            assignments,
            attempts,
            events,
            final_summary,
        })
    }

    async fn refresh_task_tree(
        &self,
        root_task_id: &str,
        store: Arc<dyn Database>,
    ) -> Result<(), ControlPlaneResponseError> {
        let tasks = store
            .list_control_tree_tasks(root_task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_load_failed",
                    "Failed to reload task tree",
                    None,
                    Some(root_task_id),
                )
            })?;
        if tasks.is_empty() {
            return Ok(());
        }

        let task_depths: HashMap<String, usize> = tasks
            .iter()
            .map(|task| (task.task_id.clone(), depth(&tasks, task)))
            .collect();
        let mut ordered_task_ids: Vec<String> =
            tasks.iter().map(|task| task.task_id.clone()).collect();
        ordered_task_ids.sort_by_key(|task_id| task_depths.get(task_id).copied().unwrap_or(0));
        ordered_task_ids.reverse();
        let children = build_children_map(&tasks);
        let mut working_tasks: HashMap<String, ControlTreeTaskRecord> = tasks
            .into_iter()
            .map(|task| (task.task_id.clone(), task))
            .collect();
        for task_id in ordered_task_ids {
            let Some(child_ids) = children.get(&task_id) else {
                continue;
            };
            let Some(task) = working_tasks.get(&task_id).cloned() else {
                continue;
            };
            let child_tasks: Vec<_> = child_ids
                .iter()
                .filter_map(|child_id| working_tasks.get(child_id).cloned())
                .collect();
            let Some((derived_state, derived_summary)) = derive_parent_state(&task, &child_tasks)
            else {
                continue;
            };
            if task.status != derived_state
                || task.summary.as_deref() != Some(derived_summary.as_str())
            {
                let mut updated = task.clone();
                let previous_state = updated.status;
                updated.status = derived_state;
                updated.summary = Some(derived_summary.clone());
                updated.updated_at_utc = truncate_to_millis(Utc::now());
                if derived_state == ControlTaskState::Done {
                    updated.completed_at_utc = Some(updated.updated_at_utc);
                    updated.last_error = None;
                    updated.terminal_category = Some(ControlTerminalCategory::Succeeded);
                    updated.terminal_reason = Some(derived_summary.clone());
                } else if derived_state == ControlTaskState::Failed {
                    updated.completed_at_utc = None;
                    updated.last_error = child_tasks
                        .iter()
                        .find_map(|child| child.last_error.clone())
                        .or_else(|| Some("A required child task failed".to_string()));
                    updated.terminal_category = Some(ControlTerminalCategory::FailedNonRetryable);
                    updated.terminal_reason = updated.last_error.clone();
                }
                store
                    .update_control_tree_task(&updated)
                    .await
                    .map_err(|e| {
                        store_error(
                            e,
                            "control_tree_rollup_failed",
                            "Failed to persist task rollup",
                            None,
                            Some(root_task_id),
                        )
                    })?;
                let event = build_tree_event(
                    &updated,
                    None,
                    None,
                    CONTROL_TASK_TREE_EVENT_ROLLUP_UPDATED,
                    Some(previous_state),
                    Some(derived_state),
                    serde_json::json!({
                        "summary": derived_summary,
                        "child_count": child_tasks.len(),
                    }),
                );
                store
                    .append_control_task_tree_event(&event)
                    .await
                    .map_err(|e| {
                        store_error(
                            e,
                            "control_tree_rollup_failed",
                            "Failed to persist rollup event",
                            None,
                            Some(root_task_id),
                        )
                    })?;
                working_tasks.insert(updated.task_id.clone(), updated);
            }
        }

        if let Some(root_task) = working_tasks.remove(root_task_id) {
            sync_root_control_task(&*store, &root_task).await?;
            if root_task.status.is_terminal() && value_is_empty(&root_task.final_summary_json) {
                persist_final_summary_for_root(root_task_id, &*store).await?;
            }
        }
        Ok(())
    }

    async fn finish_completed_task(
        &self,
        mut task: ControlTreeTaskRecord,
        completion_event: Option<ControlTaskTreeEventRecord>,
        request: &CompleteTaskRequest,
        store: Arc<dyn Database>,
    ) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
        let now = truncate_to_millis(Utc::now());
        let task_needs_repair = task.status != ControlTaskState::Done
            || task.summary.as_deref() != Some(request.summary.as_str())
            || task.current_assignment_id.is_some()
            || task.last_error.is_some()
            || task.completed_at_utc.is_none()
            || task.cancelled_at_utc.is_some()
            || task.suspended_at_utc.is_some()
            || task.terminal_category != Some(ControlTerminalCategory::Succeeded)
            || task.final_evidence_json != request.evidence_json;
        if task_needs_repair {
            task.status = ControlTaskState::Done;
            task.summary = Some(request.summary.clone());
            task.last_error = None;
            task.completed_at_utc.get_or_insert(now);
            task.cancelled_at_utc = None;
            task.suspended_at_utc = None;
            task.current_assignment_id = None;
            task.terminal_category = Some(ControlTerminalCategory::Succeeded);
            task.terminal_reason = Some(request.summary.clone());
            task.final_evidence_json = request.evidence_json.clone();
            task.updated_at_utc = now;
            store.update_control_tree_task(&task).await.map_err(|e| {
                store_error(
                    e,
                    "control_tree_complete_failed",
                    "Failed to repair completed task",
                    None,
                    Some(&task.task_id),
                )
            })?;
        }

        let completion_event_exists = load_tree_events(&*store, &task.root_task_id)
            .await?
            .into_iter()
            .any(|event| {
                event.task_id == task.task_id
                    && event.event_type == CONTROL_TASK_TREE_EVENT_COMPLETED
            });
        if !completion_event_exists {
            let event = completion_event.unwrap_or_else(|| {
                build_tree_event(
                    &task,
                    None,
                    request.attempt_id.as_deref(),
                    CONTROL_TASK_TREE_EVENT_COMPLETED,
                    None,
                    Some(ControlTaskState::Done),
                    serde_json::json!({
                        "summary": request.summary,
                        "repair": true,
                    }),
                )
            });
            store
                .append_control_task_tree_event(&event)
                .await
                .map_err(|e| {
                    store_error(
                        e,
                        "control_tree_complete_failed",
                        "Failed to persist completion event",
                        None,
                        Some(&task.task_id),
                    )
                })?;
        }
        self.refresh_task_tree(&task.root_task_id, store.clone())
            .await?;
        load_task(&*store, &task.task_id).await
    }
}

fn truncate_to_millis(timestamp: DateTime<Utc>) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(timestamp.timestamp_millis()).unwrap_or(timestamp)
}

fn validate_intent(
    intent: &TaskIntent,
    authenticated_user_id: &str,
) -> Result<(), ControlPlaneResponseError> {
    require_non_empty(&intent.intent_id, "intent_id")?;
    require_non_empty(&intent.source_system, "source_system")?;
    require_non_empty(&intent.user_id, "user_id")?;
    require_non_empty(&intent.input_text, "input_text")?;
    require_non_empty(&intent.requested_goal, "requested_goal")?;
    require_non_empty(&intent.timezone, "timezone")?;

    if intent.user_id != authenticated_user_id {
        return Err(ControlPlaneResponseError::new(
            403,
            "control_user_mismatch",
            "Authenticated user does not match TaskIntent.user_id",
        )
        .with_intent_id(intent.intent_id.clone()));
    }

    Ok(())
}

fn require_non_empty(value: &str, field: &str) -> Result<(), ControlPlaneResponseError> {
    if value.trim().is_empty() {
        return Err(ControlPlaneResponseError::new(
            400,
            "control_intent_invalid",
            format!("Field `{field}` must not be empty"),
        ));
    }
    Ok(())
}

fn build_summary(requested_goal: &str) -> String {
    let preview = truncate_chars(requested_goal.trim(), 96);
    format!("Accepted task intent: {preview}")
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut chars = input.chars();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return input.to_string();
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        out.push_str("...");
    }
    out
}

fn build_dispatch_request(intent: &TaskIntent, task_id: &str) -> DispatchRequest {
    DispatchRequest {
        dispatch_id: Uuid::new_v4().to_string(),
        task_id: task_id.to_string(),
        assignment_id: None,
        target_runtime: CONTROL_PLANE_TARGET_RUNTIME.to_string(),
        target_role: intent.requested_mode.clone(),
        goal: intent.requested_goal.clone(),
        constraints: intent.requested_constraints.clone(),
        context_ref: serde_json::json!({
            "intent_id": intent.intent_id,
            "source_system": intent.source_system,
            "channel_id": intent.channel_id,
            "external_thread_id": intent.external_thread_id,
            "project_id": intent.project_id,
            "session_id": intent.session_id,
        }),
        artifact_inputs: intent.attachments_ref.clone(),
        allowed_capabilities: Vec::new(),
        approval_context: empty_object(),
        sandbox_profile: None,
        secret_scope_ref: None,
        expected_outputs: Vec::new(),
        deadline: None,
        attempt: 0,
    }
}

fn build_accepted_event(record: &ControlTaskRecord) -> TaskEventRecord {
    TaskEventRecord {
        event_id: Uuid::new_v4().to_string(),
        parent_event_id: None,
        task_id: record.task_id.clone(),
        event_type: CONTROL_PLANE_EVENT_ACCEPTED.to_string(),
        producer_type: CONTROL_PLANE_PRODUCER_TYPE.to_string(),
        producer_id: record.accepted_by.clone(),
        seq: 1,
        attempt: 1,
        causation_id: Some(record.intent_id.clone()),
        correlation_id: Some(record.intent_id.clone()),
        observed_at_utc: record.accepted_at_utc,
        observed_at_local: None,
        timezone: record.timezone.clone(),
        node_id: record.node_id.clone(),
        payload: serde_json::json!({
            "receipt_id": record.receipt_id,
            "status": record.status,
            "queue_state": record.queue_state,
            "next_action": record.next_action,
            "dispatch_id": record.dispatch_request.dispatch_id,
            "source_observed_at_utc": record.observed_at_utc,
            "source_observed_at_local": record.observed_at_local,
        }),
    }
}

fn build_root_tree_task(record: &ControlTaskRecord) -> ControlTreeTaskRecord {
    ControlTreeTaskRecord {
        task_id: record.task_id.clone(),
        root_task_id: record.root_task_id.clone(),
        parent_task_id: None,
        title: build_tree_title(None, &record.requested_goal),
        goal: record.requested_goal.clone(),
        status: ControlTaskState::Queued,
        priority: record.priority_hint.clone(),
        requested_mode: record.requested_mode.clone(),
        source_system: record.source_system.clone(),
        channel_id: record.channel_id.clone(),
        external_thread_id: record.external_thread_id.clone(),
        user_id: record.user_id.clone(),
        project_id: record.project_id.clone(),
        session_id: record.session_id.clone(),
        node_id: record.node_id.clone(),
        created_at_utc: record.accepted_at_utc,
        updated_at_utc: record.accepted_at_utc,
        started_at_utc: None,
        completed_at_utc: None,
        cancelled_at_utc: None,
        suspended_at_utc: None,
        last_error: None,
        summary: Some(record.summary.clone()),
        retry_count: 0,
        current_assignment_id: None,
        is_required: true,
        source_trace_id: Some(record.intent_id.clone()),
        normalized_goal: record.requested_goal.trim().to_string(),
        accepted_mode: record.requested_mode.clone(),
        required_capabilities: capabilities_from_constraints(&record.requested_constraints),
        latest_attempt_id: None,
        terminal_category: None,
        terminal_reason: None,
        retry_policy: retry_policy_from_constraints(&record.requested_constraints),
        final_evidence_json: empty_array(),
        final_summary_json: empty_object(),
    }
}

fn build_tree_title(provided_title: Option<&str>, goal: &str) -> String {
    if let Some(title) = provided_title {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            return truncate_chars(trimmed, 96);
        }
    }
    truncate_chars(goal.trim(), 96)
}

fn capabilities_from_constraints(constraints: &Value) -> Vec<String> {
    constraints
        .get("required_capabilities")
        .or_else(|| constraints.get("required_skills"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn retry_policy_from_constraints(constraints: &Value) -> RetryPolicy {
    constraints
        .get("retry_policy")
        .cloned()
        .and_then(|value| serde_json::from_value::<RetryPolicy>(value).ok())
        .unwrap_or_default()
}

fn normalize_readiness_snapshots(
    required_capabilities: &[String],
    provided: Vec<CapabilityReadinessSnapshot>,
    checked_at_utc: DateTime<Utc>,
) -> Vec<CapabilityReadinessSnapshot> {
    if required_capabilities.is_empty() {
        return provided;
    }

    let mut snapshots = Vec::with_capacity(required_capabilities.len());
    for capability_id in required_capabilities {
        let maybe = provided
            .iter()
            .find(|snapshot| snapshot.capability_id == *capability_id)
            .cloned();
        snapshots.push(maybe.unwrap_or_else(|| CapabilityReadinessSnapshot {
            capability_id: capability_id.clone(),
            readiness: CapabilityReadiness::Unchecked,
            reason: "readiness was not checked by caller".to_string(),
            fallback_hint: None,
            checked_at_utc,
        }));
    }
    snapshots
}

fn readiness_has_blocker(snapshots: &[CapabilityReadinessSnapshot]) -> bool {
    snapshots
        .iter()
        .any(|snapshot| snapshot.readiness.is_blocking())
}

fn readiness_blocked_reason(snapshots: &[CapabilityReadinessSnapshot]) -> String {
    let blocked: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| snapshot.readiness.is_blocking())
        .map(|snapshot| {
            format!(
                "{}={} ({})",
                snapshot.capability_id,
                snapshot.readiness.as_str(),
                snapshot.reason
            )
        })
        .collect();
    if blocked.is_empty() {
        "Capability readiness did not block execution".to_string()
    } else {
        format!(
            "Capability readiness blocked assignment: {}",
            blocked.join("; ")
        )
    }
}

fn classify_failed_attempt(
    failure_code: &str,
    error_category: Option<&str>,
    retryable: bool,
    retry_count: i32,
    policy: &RetryPolicy,
) -> ControlTerminalCategory {
    if !retryable {
        return ControlTerminalCategory::FailedNonRetryable;
    }
    let category = error_category.unwrap_or(failure_code);
    let allowed = policy.retryable_error_categories.is_empty()
        || policy
            .retryable_error_categories
            .iter()
            .any(|item| item == category || failure_code.contains(item));
    if !allowed {
        return ControlTerminalCategory::FailedNonRetryable;
    }
    let attempts_used = u32::try_from(retry_count.max(0))
        .unwrap_or(0)
        .saturating_add(1);
    if attempts_used >= policy.max_attempts.max(1) {
        ControlTerminalCategory::FailedRetryExhausted
    } else {
        ControlTerminalCategory::WaitingForDependency
    }
}

fn recovery_action_for_attempt(
    category: Option<ControlTerminalCategory>,
    policy: &RetryPolicy,
) -> Option<String> {
    match category {
        Some(ControlTerminalCategory::WaitingForDependency) => Some(
            policy
                .backoff_hint
                .clone()
                .map(|hint| format!("retry_after_backoff:{hint}"))
                .unwrap_or_else(|| "retry_allowed".to_string()),
        ),
        Some(ControlTerminalCategory::FailedRetryExhausted) => policy
            .fallback_owner
            .clone()
            .or_else(|| policy.fallback_capability.clone())
            .map(|fallback| format!("fallback:{fallback}"))
            .or_else(|| Some("escalate_for_human".to_string())),
        Some(ControlTerminalCategory::FailedNonRetryable) => Some("do_not_retry".to_string()),
        _ => None,
    }
}

fn build_tree_event(
    task: &ControlTreeTaskRecord,
    assignment_id: Option<&str>,
    attempt_id: Option<&str>,
    event_type: &str,
    from_state: Option<ControlTaskState>,
    to_state: Option<ControlTaskState>,
    payload: Value,
) -> ControlTaskTreeEventRecord {
    ControlTaskTreeEventRecord {
        event_id: Uuid::new_v4().to_string(),
        root_task_id: task.root_task_id.clone(),
        task_id: task.task_id.clone(),
        assignment_id: assignment_id.map(ToOwned::to_owned),
        attempt_id: attempt_id.map(ToOwned::to_owned),
        event_type: event_type.to_string(),
        from_state: from_state.map(|state| state.as_str().to_string()),
        to_state: to_state.map(|state| state.as_str().to_string()),
        payload,
        created_at_utc: truncate_to_millis(Utc::now()),
        seq: 0,
    }
}

fn require_store(
    store: Option<Arc<dyn Database>>,
    intent_id: Option<&str>,
    task_id: Option<&str>,
) -> Result<Arc<dyn Database>, ControlPlaneResponseError> {
    store.ok_or_else(|| {
        let err = ControlPlaneResponseError::new(
            503,
            "control_store_unavailable",
            "Database store is required for control-plane task tree operations",
        );
        let err = if let Some(intent_id) = intent_id {
            err.with_intent_id(intent_id.to_string())
        } else {
            err
        };
        if let Some(task_id) = task_id {
            err.with_task_id(task_id.to_string())
        } else {
            err
        }
    })
}

fn store_error(
    error: crate::error::DatabaseError,
    code: &str,
    message: &str,
    intent_id: Option<&str>,
    task_id: Option<&str>,
) -> ControlPlaneResponseError {
    let err = ControlPlaneResponseError::new(500, code, format!("{message}: {error}"));
    let err = if let Some(intent_id) = intent_id {
        err.with_intent_id(intent_id.to_string())
    } else {
        err
    };
    if let Some(task_id) = task_id {
        err.with_task_id(task_id.to_string())
    } else {
        err
    }
}

async fn load_task(
    store: &dyn Database,
    task_id: &str,
) -> Result<ControlTreeTaskRecord, ControlPlaneResponseError> {
    store
        .get_control_tree_task(task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_load_failed",
                "Failed to load task tree node",
                None,
                Some(task_id),
            )
        })?
        .ok_or_else(|| {
            ControlPlaneResponseError::new(
                404,
                "control_task_not_found",
                "Task ID is not known to the control-plane task tree",
            )
            .with_task_id(task_id.to_string())
        })
}

async fn load_attempt(
    store: &dyn Database,
    task_id: &str,
    attempt_id: &str,
) -> Result<ControlTaskAttemptRecord, ControlPlaneResponseError> {
    let attempts = store
        .list_control_task_attempts(task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_load_failed",
                "Failed to load task attempts",
                None,
                Some(task_id),
            )
        })?;
    attempts
        .into_iter()
        .find(|attempt| attempt.attempt_id == attempt_id)
        .ok_or_else(|| {
            ControlPlaneResponseError::new(
                404,
                "control_attempt_not_found",
                "Attempt ID is not known for the task",
            )
            .with_task_id(task_id.to_string())
        })
}

async fn load_tree_events(
    store: &dyn Database,
    root_task_id: &str,
) -> Result<Vec<ControlTaskTreeEventRecord>, ControlPlaneResponseError> {
    store
        .list_control_task_tree_events(root_task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_load_failed",
                "Failed to load task tree events",
                None,
                Some(root_task_id),
            )
        })
}

async fn mark_attempt_completed(
    store: &dyn Database,
    task_id: &str,
    request: &CompleteTaskRequest,
    now: DateTime<Utc>,
) -> Result<(), ControlPlaneResponseError> {
    let Some(attempt_id) = request.attempt_id.as_deref() else {
        return Ok(());
    };
    let mut attempt = load_attempt(store, task_id, attempt_id).await?;
    let needs_update = attempt.status != ControlAttemptState::Succeeded
        || attempt.completed_at_utc.is_none()
        || attempt.failure_code.is_some()
        || attempt.failure_detail.is_some()
        || attempt.retryable
        || attempt.artifacts_json != request.artifacts_json
        || attempt.evidence_json != request.evidence_json;
    if !needs_update {
        return Ok(());
    }

    attempt.status = ControlAttemptState::Succeeded;
    attempt.completed_at_utc = Some(now);
    attempt.failure_code = None;
    attempt.failure_detail = None;
    attempt.retryable = false;
    attempt.artifacts_json = request.artifacts_json.clone();
    attempt.evidence_json = request.evidence_json.clone();
    attempt.updated_at_utc = now;
    store
        .update_control_task_attempt(&attempt)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_complete_failed",
                "Failed to update task attempt",
                None,
                Some(task_id),
            )
        })
}

fn ensure_task_not_terminal(task: &ControlTreeTaskRecord) -> Result<(), ControlPlaneResponseError> {
    if task.status.is_terminal() {
        return Err(ControlPlaneResponseError::new(
            409,
            "control_task_terminal",
            format!("Task is already terminal: {}", task.status.as_str()),
        )
        .with_task_id(task.task_id.clone()));
    }
    Ok(())
}

fn ensure_task_not_cancelled(
    task: &ControlTreeTaskRecord,
) -> Result<(), ControlPlaneResponseError> {
    if task.status == ControlTaskState::Cancelled {
        return Err(ControlPlaneResponseError::new(
            409,
            "control_task_cancelled",
            "Cancelled task cannot be mutated without retry",
        )
        .with_task_id(task.task_id.clone()));
    }
    Ok(())
}

async fn maybe_release_current_assignment(
    store: &dyn Database,
    task: &ControlTreeTaskRecord,
    now: DateTime<Utc>,
) -> Result<(), ControlPlaneResponseError> {
    let Some(current_assignment_id) = task.current_assignment_id.as_deref() else {
        return Ok(());
    };
    let assignments = store
        .list_control_task_assignments(&task.task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_assignment_failed",
                "Failed to load task assignments",
                None,
                Some(&task.task_id),
            )
        })?;
    if let Some(mut assignment) = assignments
        .into_iter()
        .find(|assignment| assignment.assignment_id == current_assignment_id)
        && assignment.status != ControlAssignmentStatus::Released
    {
        assignment.status = ControlAssignmentStatus::Released;
        assignment.released_at_utc = Some(now);
        assignment.updated_at_utc = now;
        store
            .update_control_task_assignment(&assignment)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_assignment_failed",
                    "Failed to release task assignment",
                    None,
                    Some(&task.task_id),
                )
            })?;
    }
    Ok(())
}

async fn maybe_abort_active_attempts(
    store: &dyn Database,
    task: &ControlTreeTaskRecord,
    now: DateTime<Utc>,
    reason: Option<&str>,
) -> Result<(), ControlPlaneResponseError> {
    let attempts = store
        .list_control_task_attempts(&task.task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_attempt_failed",
                "Failed to load task attempts",
                None,
                Some(&task.task_id),
            )
        })?;
    for mut attempt in attempts
        .into_iter()
        .filter(|attempt| attempt.status == ControlAttemptState::Started)
    {
        attempt.status = ControlAttemptState::Aborted;
        attempt.completed_at_utc = Some(now);
        attempt.failure_code = Some("cancelled".to_string());
        attempt.failure_detail = Some(
            reason
                .unwrap_or("Task cancelled while attempt was active")
                .to_string(),
        );
        attempt.retryable = false;
        attempt.updated_at_utc = now;
        store
            .update_control_task_attempt(&attempt)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_tree_attempt_failed",
                    "Failed to abort active task attempt",
                    None,
                    Some(&task.task_id),
                )
            })?;
    }
    Ok(())
}

fn build_children_map(tasks: &[ControlTreeTaskRecord]) -> HashMap<String, Vec<String>> {
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    for task in tasks {
        if let Some(parent_task_id) = task.parent_task_id.as_ref() {
            children
                .entry(parent_task_id.clone())
                .or_default()
                .push(task.task_id.clone());
        }
    }
    children
}

fn depth(tasks: &[ControlTreeTaskRecord], task: &ControlTreeTaskRecord) -> usize {
    let mut depth = 0;
    let mut current_parent = task.parent_task_id.as_ref();
    while let Some(parent_id) = current_parent {
        depth += 1;
        current_parent = tasks
            .iter()
            .find(|candidate| &candidate.task_id == parent_id)
            .and_then(|candidate| candidate.parent_task_id.as_ref());
    }
    depth
}

fn derive_parent_state(
    task: &ControlTreeTaskRecord,
    child_tasks: &[ControlTreeTaskRecord],
) -> Option<(ControlTaskState, String)> {
    if matches!(
        task.status,
        ControlTaskState::Cancelled | ControlTaskState::Suspended
    ) {
        return None;
    }
    if child_tasks.is_empty() {
        return None;
    }
    if child_tasks
        .iter()
        .all(|child| child.status == ControlTaskState::Done)
    {
        return Some((
            ControlTaskState::Done,
            format!("All {} child tasks completed", child_tasks.len()),
        ));
    }
    if child_tasks
        .iter()
        .any(|child| child.is_required && child.status == ControlTaskState::Failed)
    {
        return Some((
            ControlTaskState::Failed,
            "A required child task failed".to_string(),
        ));
    }
    if child_tasks
        .iter()
        .all(|child| child.status == ControlTaskState::Cancelled)
    {
        return Some((
            ControlTaskState::Cancelled,
            format!("All {} child tasks cancelled", child_tasks.len()),
        ));
    }
    if child_tasks
        .iter()
        .any(|child| child.status == ControlTaskState::Running)
    {
        return Some((
            ControlTaskState::Running,
            "Child tasks are running".to_string(),
        ));
    }
    if child_tasks
        .iter()
        .any(|child| child.status == ControlTaskState::Suspended)
    {
        return Some((
            ControlTaskState::Suspended,
            "Child tasks are suspended".to_string(),
        ));
    }
    if child_tasks
        .iter()
        .any(|child| child.status == ControlTaskState::Waiting)
    {
        return Some((
            ControlTaskState::Waiting,
            "Child tasks are waiting".to_string(),
        ));
    }
    if child_tasks
        .iter()
        .any(|child| child.status == ControlTaskState::Queued)
    {
        return Some((
            ControlTaskState::Queued,
            "Child tasks are queued".to_string(),
        ));
    }
    if child_tasks.iter().all(|child| {
        matches!(
            child.status,
            ControlTaskState::Done | ControlTaskState::Cancelled
        )
    }) {
        return Some((
            ControlTaskState::Done,
            format!(
                "All live child tasks completed ({} total)",
                child_tasks.len()
            ),
        ));
    }
    None
}

fn collect_cancel_targets(
    tasks: &[ControlTreeTaskRecord],
    task_id: &str,
    propagate_to_children: bool,
) -> Vec<String> {
    if !propagate_to_children {
        return vec![task_id.to_string()];
    }
    let children = build_children_map(tasks);
    let mut queue = VecDeque::from([task_id.to_string()]);
    let mut targets = Vec::new();
    while let Some(current) = queue.pop_front() {
        targets.push(current.clone());
        if let Some(child_ids) = children.get(&current) {
            for child_id in child_ids {
                queue.push_back(child_id.clone());
            }
        }
    }
    targets
}

fn build_final_summary(
    root_task_id: &str,
    tasks: &[ControlTreeTaskRecord],
    assignments: &[ControlTaskAssignmentRecord],
    attempts: &[ControlTaskAttemptRecord],
    events: &[ControlTaskTreeEventRecord],
    generated_at_utc: DateTime<Utc>,
) -> Option<ControlFinalSummary> {
    let root = tasks.iter().find(|task| task.task_id == root_task_id)?;
    if !root.status.is_terminal() {
        return None;
    }

    let completed_subtasks = tasks
        .iter()
        .filter(|task| task.parent_task_id.is_some() && task.status == ControlTaskState::Done)
        .map(|task| task.task_id.clone())
        .collect::<Vec<_>>();
    let failed_subtasks = tasks
        .iter()
        .filter(|task| task.parent_task_id.is_some() && task.status == ControlTaskState::Failed)
        .map(|task| task.task_id.clone())
        .collect::<Vec<_>>();
    let skipped_subtasks = tasks
        .iter()
        .filter(|task| {
            task.parent_task_id.is_some()
                && matches!(
                    task.status,
                    ControlTaskState::Cancelled | ControlTaskState::Suspended
                )
        })
        .map(|task| task.task_id.clone())
        .collect::<Vec<_>>();
    let readiness_problems = readiness_problems_from_assignments(assignments);
    let evidence_refs = evidence_from_attempts(attempts);
    let evidence_sufficient = root.status != ControlTaskState::Done
        || !attempts
            .iter()
            .filter(|attempt| attempt.status == ControlAttemptState::Succeeded)
            .all(|attempt| value_is_empty(&attempt.evidence_json));
    let remaining_manual_action = match root.terminal_category {
        Some(ControlTerminalCategory::EscalatedForHuman) => {
            Some("human_review_required".to_string())
        }
        Some(ControlTerminalCategory::FailedRetryExhausted) => {
            Some("retry_exhausted_review_or_fallback".to_string())
        }
        Some(ControlTerminalCategory::FailedNonRetryable) => {
            Some("non_retryable_failure_review".to_string())
        }
        Some(ControlTerminalCategory::WaitingForDependency) => {
            Some("dependency_or_capability_required".to_string())
        }
        Some(ControlTerminalCategory::SuspendedByUser) => Some("resume_or_cancel".to_string()),
        _ => None,
    };

    Some(ControlFinalSummary {
        schema_version: default_schema_version(),
        root_task_id: root.root_task_id.clone(),
        root_goal: root.normalized_goal.clone(),
        final_state: root.status.as_str().to_string(),
        terminal_reason: root.terminal_reason.clone().or(root.summary.clone()),
        completed_subtasks,
        failed_subtasks,
        skipped_subtasks,
        retries_performed: events
            .iter()
            .filter(|event| event.event_type == CONTROL_TASK_TREE_EVENT_RETRIED)
            .count() as u32,
        readiness_problems,
        evidence_refs,
        evidence_sufficient,
        remaining_manual_action,
        generated_at_utc,
    })
}

fn final_summary_from_task(
    tasks: &[ControlTreeTaskRecord],
    root_task_id: &str,
) -> Option<ControlFinalSummary> {
    let root = tasks.iter().find(|task| task.task_id == root_task_id)?;
    if value_is_empty(&root.final_summary_json) {
        return None;
    }
    serde_json::from_value(root.final_summary_json.clone()).ok()
}

async fn persist_final_summary_for_root(
    root_task_id: &str,
    store: &dyn Database,
) -> Result<(), ControlPlaneResponseError> {
    let tasks = store
        .list_control_tree_tasks(root_task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_final_summary_failed",
                "Failed to load tasks for final summary",
                None,
                Some(root_task_id),
            )
        })?;
    let mut assignments = Vec::new();
    let mut attempts = Vec::new();
    for task in &tasks {
        let mut task_assignments = store
            .list_control_task_assignments(&task.task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_final_summary_failed",
                    "Failed to load assignments for final summary",
                    None,
                    Some(root_task_id),
                )
            })?;
        let mut task_attempts = store
            .list_control_task_attempts(&task.task_id)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_final_summary_failed",
                    "Failed to load attempts for final summary",
                    None,
                    Some(root_task_id),
                )
            })?;
        assignments.append(&mut task_assignments);
        attempts.append(&mut task_attempts);
    }
    let events = store
        .list_control_task_tree_events(root_task_id)
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_final_summary_failed",
                "Failed to load events for final summary",
                None,
                Some(root_task_id),
            )
        })?;
    let generated_at_utc = truncate_to_millis(Utc::now());
    let Some(summary) = build_final_summary(
        root_task_id,
        &tasks,
        &assignments,
        &attempts,
        &events,
        generated_at_utc,
    ) else {
        return Ok(());
    };
    let summary_json = serde_json::to_value(&summary).map_err(|e| {
        ControlPlaneResponseError::new(
            500,
            "control_final_summary_serialize_failed",
            format!("Failed to serialize final summary: {e}"),
        )
        .with_task_id(root_task_id.to_string())
    })?;
    let Some(mut root) = tasks
        .iter()
        .find(|task| task.task_id == root_task_id)
        .cloned()
    else {
        return Ok(());
    };
    root.final_summary_json = summary_json.clone();
    root.final_evidence_json = summary.evidence_refs.clone();
    root.updated_at_utc = generated_at_utc;
    store.update_control_tree_task(&root).await.map_err(|e| {
        store_error(
            e,
            "control_final_summary_failed",
            "Failed to persist final summary",
            None,
            Some(&root.task_id),
        )
    })?;

    let has_summary_event = events.iter().any(|event| {
        event.task_id == root.task_id && event.event_type == CONTROL_TASK_TREE_EVENT_FINAL_SUMMARY
    });
    if !has_summary_event {
        let event = build_tree_event(
            &root,
            None,
            root.latest_attempt_id.as_deref(),
            CONTROL_TASK_TREE_EVENT_FINAL_SUMMARY,
            None,
            Some(root.status),
            summary_json,
        );
        store
            .append_control_task_tree_event(&event)
            .await
            .map_err(|e| {
                store_error(
                    e,
                    "control_final_summary_failed",
                    "Failed to persist final summary event",
                    None,
                    Some(&root.task_id),
                )
            })?;
    }
    Ok(())
}

fn readiness_problems_from_assignments(
    assignments: &[ControlTaskAssignmentRecord],
) -> Vec<CapabilityReadinessSnapshot> {
    assignments
        .iter()
        .flat_map(|assignment| {
            serde_json::from_value::<Vec<CapabilityReadinessSnapshot>>(
                assignment.readiness_snapshot_json.clone(),
            )
            .unwrap_or_default()
        })
        .filter(|snapshot| snapshot.readiness != CapabilityReadiness::Effective)
        .collect()
}

fn evidence_from_attempts(attempts: &[ControlTaskAttemptRecord]) -> Value {
    let evidence = attempts
        .iter()
        .filter(|attempt| !value_is_empty(&attempt.evidence_json))
        .map(|attempt| {
            serde_json::json!({
                "attempt_id": attempt.attempt_id,
                "task_id": attempt.task_id,
                "evidence": attempt.evidence_json,
            })
        })
        .collect::<Vec<_>>();
    Value::Array(evidence)
}

fn value_is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

fn queue_state_for_task(state: ControlTaskState) -> &'static str {
    match state {
        ControlTaskState::Queued => "queued",
        ControlTaskState::Running => "running",
        ControlTaskState::Waiting => "waiting",
        ControlTaskState::Suspended => "suspended",
        ControlTaskState::Done => "completed",
        ControlTaskState::Failed => "failed",
        ControlTaskState::Cancelled => "cancelled",
    }
}

fn next_action_for_task(state: ControlTaskState) -> &'static str {
    match state {
        ControlTaskState::Queued | ControlTaskState::Waiting => {
            CONTROL_PLANE_NEXT_ACTION_DISPATCH_PENDING
        }
        ControlTaskState::Running => "await_execution",
        ControlTaskState::Suspended => "resume_or_cancel",
        ControlTaskState::Done | ControlTaskState::Failed | ControlTaskState::Cancelled => {
            "return_to_chimera_core"
        }
    }
}

fn execution_result_for_root(task: &ControlTreeTaskRecord) -> Option<ExecutionResult> {
    if !task.status.is_terminal() {
        return None;
    }
    let attempt = u32::try_from(task.retry_count.max(0))
        .unwrap_or(0)
        .saturating_add(1);
    Some(ExecutionResult {
        result_id: Uuid::new_v4().to_string(),
        task_id: task.task_id.clone(),
        assignment_id: None,
        status: task.status.as_str().to_string(),
        summary: task
            .summary
            .clone()
            .unwrap_or_else(|| format!("Root task is {}", task.status.as_str())),
        artifact_refs: empty_array(),
        evidence_refs: task.final_evidence_json.clone(),
        suggested_next_actions: vec!["return_to_chimera_core".to_string()],
        completed_at_utc: task.completed_at_utc.or(task.cancelled_at_utc),
        producer_type: CONTROL_PLANE_PRODUCER_TYPE.to_string(),
        producer_id: CONTROL_PLANE_ACCEPTED_BY.to_string(),
        attempt,
    })
}

async fn sync_root_control_task(
    store: &dyn Database,
    root_task: &ControlTreeTaskRecord,
) -> Result<(), ControlPlaneResponseError> {
    store
        .update_control_task_record_from_tree(
            &root_task.task_id,
            root_task.status.as_str(),
            queue_state_for_task(root_task.status),
            next_action_for_task(root_task.status),
            root_task
                .summary
                .as_deref()
                .unwrap_or("Task tree updated from durable facts"),
            &execution_result_for_root(root_task),
        )
        .await
        .map_err(|e| {
            store_error(
                e,
                "control_tree_root_sync_failed",
                "Failed to sync root task summary",
                None,
                Some(&root_task.task_id),
            )
        })
}

fn canonical_json_value(value: Value) -> Value {
    match value {
        Value::Array(values) => {
            Value::Array(values.into_iter().map(canonical_json_value).collect())
        }
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let mut sorted = serde_json::Map::with_capacity(entries.len());
            for (key, value) in entries {
                sorted.insert(key, canonical_json_value(value));
            }
            Value::Object(sorted)
        }
        other => other,
    }
}

fn hash_json_value(value: &Value) -> String {
    let bytes =
        serde_json::to_vec(value).expect("serializing canonical JSON value should not fail");
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;

    fn sample_intent(intent_id: &str, user_id: &str) -> TaskIntent {
        TaskIntent {
            schema_version: default_schema_version(),
            intent_id: intent_id.to_string(),
            source_system: "chimera-core".to_string(),
            channel_id: Some("gateway".to_string()),
            external_thread_id: Some("thread-123".to_string()),
            user_id: user_id.to_string(),
            project_id: Some("project-abc".to_string()),
            session_id: Some("session-xyz".to_string()),
            input_text: "Summarize the latest deployment health.".to_string(),
            attachments_ref: serde_json::json!([
                {"kind": "doc", "id": "artifact-1"}
            ]),
            interaction_summary: Some("handoff from control shell".to_string()),
            requested_goal: "Assess the deployment status and propose the next action.".to_string(),
            requested_constraints: serde_json::json!({
                "max_runtime_s": 90,
                "must_return_json": true
            }),
            priority_hint: Some("high".to_string()),
            risk_hint: Some("medium".to_string()),
            requested_mode: Some("worker".to_string()),
            observed_at_utc: DateTime::parse_from_rfc3339("2026-04-06T08:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            observed_at_local: Some("2026-04-06T16:00:00+08:00".to_string()),
            timezone: "Asia/Shanghai".to_string(),
            node_id: Some("chimera-core-node-a".to_string()),
        }
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn accept_task_intent_persists_receipt_dispatch_and_event() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;

        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-accept-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        assert_eq!(receipt.intent_id, "intent-accept-1");
        assert_eq!(receipt.status, CONTROL_PLANE_STATUS_ACCEPTED);
        assert_eq!(
            receipt.next_action,
            CONTROL_PLANE_NEXT_ACTION_DISPATCH_PENDING
        );

        let record = db
            .get_control_task_by_intent_id("intent-accept-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(record.task_id, receipt.task_id);
        assert_eq!(record.dispatch_request.task_id, receipt.task_id);
        assert_eq!(
            record.dispatch_request.target_runtime,
            CONTROL_PLANE_TARGET_RUNTIME
        );
        assert_eq!(
            record.observed_at_utc,
            sample_intent("intent-accept-1", "alice").observed_at_utc
        );
        assert_eq!(
            record.observed_at_local,
            Some("2026-04-06T16:00:00+08:00".to_string())
        );
        assert_eq!(record.timezone, "Asia/Shanghai");

        let events = db.list_control_task_events(&receipt.task_id).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, CONTROL_PLANE_EVENT_ACCEPTED);
        assert_eq!(events[0].seq, 1);
        assert_eq!(events[0].timezone, "Asia/Shanghai");
        assert_eq!(events[0].observed_at_utc, receipt.accepted_at_utc);
        assert_eq!(events[0].observed_at_local, None);
        assert_eq!(
            events[0].payload["source_observed_at_local"],
            "2026-04-06T16:00:00+08:00"
        );
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn duplicate_same_payload_returns_same_receipt_without_duplicate_event() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let intent = sample_intent("intent-dedupe-1", "alice");

        let first = manager
            .accept_task_intent(intent.clone(), "alice", Some(db.clone()))
            .await
            .unwrap();
        let second = manager
            .accept_task_intent(intent, "alice", Some(db.clone()))
            .await
            .unwrap();

        assert_eq!(first, second);
        let events = db.list_control_task_events(&first.task_id).await.unwrap();
        assert_eq!(events.len(), 1);
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn accept_task_intent_creates_root_tree_node() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;

        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-root-tree-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let root_task = db.get_control_tree_task(&receipt.task_id).await;
        assert!(root_task.unwrap().is_some());
        let snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db))
            .await
            .unwrap();
        assert_eq!(snapshot.tasks.len(), 1);
        assert_eq!(snapshot.events.len(), 1);
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn grandchild_completion_rolls_up_all_ancestors() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-tree-grandchild-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let child = manager
            .create_child_task(
                &receipt.task_id,
                CreateChildTaskRequest {
                    goal: "Parent node".to_string(),
                    title: Some("child".to_string()),
                    priority: None,
                    requested_mode: Some("worker".to_string()),
                    is_required: true,
                    required_capabilities: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let grandchild = manager
            .create_child_task(
                &child.task_id,
                CreateChildTaskRequest {
                    goal: "Leaf node".to_string(),
                    title: Some("grandchild".to_string()),
                    priority: None,
                    requested_mode: Some("worker".to_string()),
                    is_required: true,
                    required_capabilities: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let completed = manager
            .complete_task(
                &grandchild.task_id,
                CompleteTaskRequest {
                    summary: "leaf done".to_string(),
                    attempt_id: None,
                    artifacts_json: empty_array(),
                    evidence_json: empty_array(),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(completed.status, ControlTaskState::Done);

        let snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db.clone()))
            .await
            .unwrap();
        let root = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == receipt.task_id)
            .unwrap();
        let child_after = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == child.task_id)
            .unwrap();
        let grandchild_after = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == grandchild.task_id)
            .unwrap();
        assert_eq!(root.status, ControlTaskState::Done);
        assert_eq!(child_after.status, ControlTaskState::Done);
        assert_eq!(grandchild_after.status, ControlTaskState::Done);

        let control_record = db
            .get_control_task_by_intent_id("intent-tree-grandchild-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(control_record.status, ControlTaskState::Done.as_str());
        assert_eq!(control_record.queue_state, "completed");
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn child_fail_retry_and_complete_updates_rollup() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-tree-retry-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let child = manager
            .create_child_task(
                &receipt.task_id,
                CreateChildTaskRequest {
                    goal: "Fetch evidence".to_string(),
                    title: Some("evidence".to_string()),
                    priority: None,
                    requested_mode: Some("worker".to_string()),
                    is_required: true,
                    required_capabilities: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let assignment = manager
            .claim_task(
                &child.task_id,
                ClaimTaskRequest {
                    assignee_type: "worker".to_string(),
                    assignee_id: "w1".to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let attempt = manager
            .start_attempt(
                &child.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id.clone()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let failed = manager
            .fail_attempt(
                &child.task_id,
                FailAttemptRequest {
                    attempt_id: attempt.attempt_id.clone(),
                    failure_code: "timeout".to_string(),
                    failure_detail: "worker timed out".to_string(),
                    retryable: true,
                    error_category: Some("timeout".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(failed.status, ControlTaskState::Failed);

        let retried = manager
            .retry_task(
                &child.task_id,
                RetryTaskRequest {
                    summary: Some("retry queued".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(retried.status, ControlTaskState::Queued);

        let second_attempt = manager
            .start_attempt(
                &child.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(second_attempt.attempt_index, 2);

        let completed = manager
            .complete_task(
                &child.task_id,
                CompleteTaskRequest {
                    summary: "child done".to_string(),
                    attempt_id: Some(second_attempt.attempt_id),
                    artifacts_json: empty_array(),
                    evidence_json: empty_array(),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(completed.status, ControlTaskState::Done);

        let snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db))
            .await
            .unwrap();
        assert_eq!(snapshot.tasks.len(), 2);
        let root = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == receipt.task_id)
            .unwrap();
        assert_eq!(root.status, ControlTaskState::Done);
        assert_eq!(snapshot.attempts.len(), 2);
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn readiness_blocking_assignment_enters_waiting_truth_state() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let mut intent = sample_intent("intent-readiness-block-1", "alice");
        intent.requested_constraints = serde_json::json!({
            "required_capabilities": ["futu-data"]
        });
        let receipt = manager
            .accept_task_intent(intent, "alice", Some(db.clone()))
            .await
            .unwrap();

        let checked_at_utc = truncate_to_millis(Utc::now());
        let assignment = manager
            .claim_task(
                &receipt.task_id,
                ClaimTaskRequest {
                    assignee_type: "skill".to_string(),
                    assignee_id: "futu-data".to_string(),
                    required_capabilities: vec!["futu-data".to_string()],
                    readiness_snapshots: vec![CapabilityReadinessSnapshot {
                        capability_id: "futu-data".to_string(),
                        readiness: CapabilityReadiness::Unavailable,
                        reason: "futu-opend tcp probe failed".to_string(),
                        fallback_hint: Some("use stale cache if allowed".to_string()),
                        checked_at_utc,
                    }],
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let task = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(task.status, ControlTaskState::Waiting);
        assert_eq!(
            task.terminal_category,
            Some(ControlTerminalCategory::WaitingForDependency)
        );
        assert_eq!(assignment.required_capabilities, vec!["futu-data"]);
        assert_eq!(
            serde_json::from_value::<Vec<CapabilityReadinessSnapshot>>(
                assignment.readiness_snapshot_json
            )
            .unwrap()[0]
                .readiness,
            CapabilityReadiness::Unavailable
        );
        let err = manager
            .start_attempt(
                &receipt.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id.clone()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap_err();
        assert_eq!(err.http_status(), 409);
        assert_eq!(
            err.to_envelope().error.code,
            "control_task_waiting_for_dependency"
        );

        let snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db))
            .await
            .unwrap();
        assert!(snapshot.events.iter().any(|event| {
            event.event_type == CONTROL_TASK_TREE_EVENT_READINESS_BLOCKED
                && event.task_id == receipt.task_id
        }));
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn retry_policy_classifies_retry_exhaustion() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let mut intent = sample_intent("intent-retry-exhausted-1", "alice");
        intent.requested_constraints = serde_json::json!({
            "retry_policy": {
                "max_attempts": 1,
                "retryable_error_categories": ["timeout"],
                "backoff_hint": "none",
                "human_intervention_after_attempts": 1
            }
        });
        let receipt = manager
            .accept_task_intent(intent, "alice", Some(db.clone()))
            .await
            .unwrap();
        let assignment = manager
            .claim_task(
                &receipt.task_id,
                ClaimTaskRequest {
                    assignee_type: "worker".to_string(),
                    assignee_id: "w1".to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let attempt = manager
            .start_attempt(
                &receipt.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .fail_attempt(
                &receipt.task_id,
                FailAttemptRequest {
                    attempt_id: attempt.attempt_id.clone(),
                    failure_code: "timeout".to_string(),
                    failure_detail: "still timed out".to_string(),
                    retryable: true,
                    error_category: Some("timeout".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let attempts = db
            .list_control_task_attempts(&receipt.task_id)
            .await
            .unwrap();
        assert_eq!(
            attempts[0].terminal_category,
            Some(ControlTerminalCategory::FailedRetryExhausted)
        );
        assert_eq!(
            attempts[0].recovery_action.as_deref(),
            Some("escalate_for_human")
        );
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn final_summary_is_derived_from_attempt_evidence() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-final-summary-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();
        let assignment = manager
            .claim_task(
                &receipt.task_id,
                ClaimTaskRequest {
                    assignee_type: "worker".to_string(),
                    assignee_id: "w1".to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let attempt = manager
            .start_attempt(
                &receipt.task_id,
                StartAttemptRequest {
                    assignment_id: Some(assignment.assignment_id),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .complete_task(
                &receipt.task_id,
                CompleteTaskRequest {
                    summary: "root done with evidence".to_string(),
                    attempt_id: Some(attempt.attempt_id),
                    artifacts_json: empty_array(),
                    evidence_json: serde_json::json!([{"kind": "log", "id": "evt-1"}]),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db.clone()))
            .await
            .unwrap();
        let summary = snapshot.final_summary.unwrap();
        assert_eq!(summary.final_state, "done");
        assert!(summary.evidence_sufficient);
        assert_eq!(summary.evidence_refs.as_array().unwrap().len(), 1);

        let root = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!value_is_empty(&root.final_summary_json));
        let summary_json_after_first_query = root.final_summary_json.clone();
        let updated_at_after_first_query = root.updated_at_utc;
        let second_snapshot = manager
            .get_task_tree(&receipt.task_id, Some(db.clone()))
            .await
            .unwrap();
        assert!(second_snapshot.final_summary.is_some());
        let root_after_second_query = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            root_after_second_query.final_summary_json,
            summary_json_after_first_query
        );
        assert_eq!(
            root_after_second_query.updated_at_utc,
            updated_at_after_first_query
        );
        let events = db
            .list_control_task_tree_events(&receipt.task_id)
            .await
            .unwrap();
        assert!(events.iter().any(|event| {
            event.event_type == CONTROL_TASK_TREE_EVENT_FINAL_SUMMARY
                && event.task_id == receipt.task_id
        }));
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn complete_task_repairs_missing_event_and_root_sync() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-tree-repair-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let now = truncate_to_millis(Utc::now());
        let mut root = db
            .get_control_tree_task(&receipt.task_id)
            .await
            .unwrap()
            .unwrap();
        root.status = ControlTaskState::Done;
        root.summary = Some("root done".to_string());
        root.completed_at_utc = Some(now);
        root.updated_at_utc = now;
        root.current_assignment_id = None;
        db.update_control_tree_task(&root).await.unwrap();

        let accepted_record = db
            .get_control_task_by_intent_id("intent-tree-repair-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(accepted_record.status, CONTROL_PLANE_STATUS_ACCEPTED);
        assert!(accepted_record.latest_execution_result.is_none());

        let repaired = manager
            .complete_task(
                &receipt.task_id,
                CompleteTaskRequest {
                    summary: "root done".to_string(),
                    attempt_id: None,
                    artifacts_json: empty_array(),
                    evidence_json: empty_array(),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(repaired.status, ControlTaskState::Done);

        let events = db
            .list_control_task_tree_events(&receipt.task_id)
            .await
            .unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|event| {
                    event.task_id == receipt.task_id
                        && event.event_type == CONTROL_TASK_TREE_EVENT_COMPLETED
                })
                .count(),
            1
        );

        let repaired_record = db
            .get_control_task_by_intent_id("intent-tree-repair-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(repaired_record.status, ControlTaskState::Done.as_str());
        assert_eq!(repaired_record.queue_state, "completed");
        assert_eq!(
            repaired_record
                .latest_execution_result
                .as_ref()
                .map(|result| result.attempt),
            Some(1)
        );
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn root_execution_result_attempt_matches_retry_count_plus_one() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-root-attempt-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let first_assignment = manager
            .claim_task(
                &receipt.task_id,
                ClaimTaskRequest {
                    assignee_type: "worker".to_string(),
                    assignee_id: "w-root".to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let first_attempt = manager
            .start_attempt(
                &receipt.task_id,
                StartAttemptRequest {
                    assignment_id: Some(first_assignment.assignment_id),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .fail_attempt(
                &receipt.task_id,
                FailAttemptRequest {
                    attempt_id: first_attempt.attempt_id,
                    failure_code: "timeout".to_string(),
                    failure_detail: "root timed out".to_string(),
                    retryable: true,
                    error_category: Some("timeout".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .retry_task(
                &receipt.task_id,
                RetryTaskRequest {
                    summary: Some("retry root".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let second_assignment = manager
            .claim_task(
                &receipt.task_id,
                ClaimTaskRequest {
                    assignee_type: "worker".to_string(),
                    assignee_id: "w-root".to_string(),
                    required_capabilities: Vec::new(),
                    readiness_snapshots: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let second_attempt = manager
            .start_attempt(
                &receipt.task_id,
                StartAttemptRequest {
                    assignment_id: Some(second_assignment.assignment_id),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .complete_task(
                &receipt.task_id,
                CompleteTaskRequest {
                    summary: "root done".to_string(),
                    attempt_id: Some(second_attempt.attempt_id),
                    artifacts_json: empty_array(),
                    evidence_json: empty_array(),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();

        let control_record = db
            .get_control_task_by_intent_id("intent-root-attempt-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            control_record
                .latest_execution_result
                .as_ref()
                .map(|result| result.attempt),
            Some(2)
        );
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn suspend_resume_and_cancel_keep_structure() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let receipt = manager
            .accept_task_intent(
                sample_intent("intent-tree-suspend-1", "alice"),
                "alice",
                Some(db.clone()),
            )
            .await
            .unwrap();

        let child = manager
            .create_child_task(
                &receipt.task_id,
                CreateChildTaskRequest {
                    goal: "Investigate".to_string(),
                    title: None,
                    priority: None,
                    requested_mode: Some("worker".to_string()),
                    is_required: true,
                    required_capabilities: Vec::new(),
                    retry_policy: None,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        manager
            .suspend_task(
                &child.task_id,
                SuspendTaskRequest {
                    reason: Some("operator hold".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let resumed = manager
            .resume_task(
                &child.task_id,
                ResumeTaskRequest {
                    reason: Some("resume".to_string()),
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        assert_eq!(resumed.status, ControlTaskState::Queued);

        let snapshot = manager
            .cancel_task(
                &receipt.task_id,
                CancelTaskRequest {
                    reason: Some("stop root only".to_string()),
                    propagate_to_children: false,
                },
                Some(db.clone()),
            )
            .await
            .unwrap();
        let root = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == receipt.task_id)
            .unwrap();
        let child_after_cancel = snapshot
            .tasks
            .iter()
            .find(|task| task.task_id == child.task_id)
            .unwrap();
        assert_eq!(root.status, ControlTaskState::Cancelled);
        assert_eq!(child_after_cancel.status, ControlTaskState::Queued);

        let propagated = manager
            .cancel_task(
                &child.task_id,
                CancelTaskRequest {
                    reason: Some("stop child".to_string()),
                    propagate_to_children: true,
                },
                Some(db),
            )
            .await
            .unwrap();
        let child_after_propagated = propagated
            .tasks
            .iter()
            .find(|task| task.task_id == child.task_id)
            .unwrap();
        assert_eq!(child_after_propagated.status, ControlTaskState::Cancelled);
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn duplicate_conflicting_payload_is_rejected_safely() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;
        let first = sample_intent("intent-conflict-1", "alice");
        manager
            .accept_task_intent(first, "alice", Some(db.clone()))
            .await
            .unwrap();

        let mut conflicting = sample_intent("intent-conflict-1", "alice");
        conflicting.input_text = "Conflicting payload".to_string();

        let err = manager
            .accept_task_intent(conflicting, "alice", Some(db))
            .await
            .unwrap_err();
        assert_eq!(err.http_status(), 409);
        assert_eq!(err.to_envelope().error.code, "control_task_conflict");
    }

    #[cfg(feature = "libsql")]
    #[tokio::test]
    async fn mismatched_user_is_rejected_before_writing() {
        let (db, _dir) = test_db().await;
        let manager = ControlPlaneManager;

        let err = manager
            .accept_task_intent(
                sample_intent("intent-user-mismatch", "alice"),
                "bob",
                Some(db.clone()),
            )
            .await
            .unwrap_err();
        assert_eq!(err.http_status(), 403);
        assert!(
            db.get_control_task_by_intent_id("intent-user-mismatch")
                .await
                .unwrap()
                .is_none()
        );
    }
}
