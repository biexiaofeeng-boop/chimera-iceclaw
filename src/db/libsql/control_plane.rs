//! Control-plane persistence for the libSQL backend.

use async_trait::async_trait;
use libsql::params;

use super::{
    LibSqlBackend, fmt_opt_ts, fmt_ts, get_i64, get_json, get_opt_bool, get_opt_text, get_opt_ts,
    get_text, get_ts,
};
use crate::control_plane::{
    ControlAssignmentStatus, ControlAttemptState, ControlTaskAcceptance,
    ControlTaskAssignmentRecord, ControlTaskAttemptRecord, ControlTaskRecord, ControlTaskState,
    ControlTaskTreeEventRecord, ControlTerminalCategory, ControlTreeTaskRecord, DispatchRequest,
    ExecutionResult, RetryPolicy, TaskEventRecord,
};
use crate::db::ControlPlaneStore;
use crate::error::DatabaseError;

fn encode_json(value: &serde_json::Value) -> Result<String, DatabaseError> {
    serde_json::to_string(value).map_err(|e| DatabaseError::Serialization(e.to_string()))
}

fn encode_dispatch_request(value: &DispatchRequest) -> Result<String, DatabaseError> {
    serde_json::to_string(value).map_err(|e| DatabaseError::Serialization(e.to_string()))
}

fn encode_execution_result(
    value: &Option<ExecutionResult>,
) -> Result<Option<String>, DatabaseError> {
    value
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| DatabaseError::Serialization(e.to_string()))
}

fn encode_retry_policy(value: &RetryPolicy) -> Result<String, DatabaseError> {
    serde_json::to_string(value).map_err(|e| DatabaseError::Serialization(e.to_string()))
}

fn parse_task_state(value: &str) -> Result<ControlTaskState, DatabaseError> {
    ControlTaskState::from_str(value)
        .ok_or_else(|| DatabaseError::Query(format!("Unknown control task state value: {value}")))
}

fn parse_assignment_status(value: &str) -> Result<ControlAssignmentStatus, DatabaseError> {
    ControlAssignmentStatus::from_str(value)
        .ok_or_else(|| DatabaseError::Query(format!("Unknown assignment status value: {value}")))
}

fn parse_attempt_state(value: &str) -> Result<ControlAttemptState, DatabaseError> {
    ControlAttemptState::from_str(value)
        .ok_or_else(|| DatabaseError::Query(format!("Unknown attempt state value: {value}")))
}

fn parse_terminal_category(value: &str) -> Result<ControlTerminalCategory, DatabaseError> {
    ControlTerminalCategory::from_str(value)
        .ok_or_else(|| DatabaseError::Query(format!("Unknown terminal category value: {value}")))
}

fn decode_control_task(row: &libsql::Row) -> Result<ControlTaskRecord, DatabaseError> {
    let dispatch_request: DispatchRequest =
        serde_json::from_value(get_json(row, 30)).map_err(|e| {
            DatabaseError::Query(format!(
                "Failed to decode control task dispatch_request_json: {e}"
            ))
        })?;
    let latest_execution_result = match get_opt_text(row, 31) {
        Some(raw) => Some(serde_json::from_str::<ExecutionResult>(&raw).map_err(|e| {
            DatabaseError::Query(format!(
                "Failed to decode control task latest_execution_result_json: {e}"
            ))
        })?),
        None => None,
    };

    Ok(ControlTaskRecord {
        receipt_id: get_text(row, 0),
        intent_id: get_text(row, 1),
        task_id: get_text(row, 2),
        root_task_id: get_text(row, 3),
        source_system: get_text(row, 4),
        channel_id: get_opt_text(row, 5),
        external_thread_id: get_opt_text(row, 6),
        user_id: get_text(row, 7),
        project_id: get_opt_text(row, 8),
        session_id: get_opt_text(row, 9),
        input_text: get_text(row, 10),
        attachments_ref: get_json(row, 11),
        interaction_summary: get_opt_text(row, 12),
        requested_goal: get_text(row, 13),
        requested_constraints: get_json(row, 14),
        priority_hint: get_opt_text(row, 15),
        risk_hint: get_opt_text(row, 16),
        requested_mode: get_opt_text(row, 17),
        observed_at_utc: get_ts(row, 18),
        observed_at_local: get_opt_text(row, 19),
        timezone: get_text(row, 20),
        node_id: get_opt_text(row, 21),
        status: get_text(row, 22),
        accepted_by: get_text(row, 23),
        accepted_at_utc: get_ts(row, 24),
        queue_state: get_text(row, 25),
        next_action: get_text(row, 26),
        summary: get_text(row, 27),
        intent_payload: get_json(row, 28),
        intent_payload_hash: get_text(row, 29),
        dispatch_request,
        latest_execution_result,
    })
}

fn decode_tree_task(row: &libsql::Row) -> Result<ControlTreeTaskRecord, DatabaseError> {
    Ok(ControlTreeTaskRecord {
        task_id: get_text(row, 0),
        root_task_id: get_text(row, 1),
        parent_task_id: get_opt_text(row, 2),
        title: get_text(row, 3),
        goal: get_text(row, 4),
        status: parse_task_state(&get_text(row, 5))?,
        priority: get_opt_text(row, 6),
        requested_mode: get_opt_text(row, 7),
        source_system: get_text(row, 8),
        channel_id: get_opt_text(row, 9),
        external_thread_id: get_opt_text(row, 10),
        user_id: get_text(row, 11),
        project_id: get_opt_text(row, 12),
        session_id: get_opt_text(row, 13),
        node_id: get_opt_text(row, 14),
        created_at_utc: get_ts(row, 15),
        updated_at_utc: get_ts(row, 16),
        started_at_utc: get_opt_ts(row, 17),
        completed_at_utc: get_opt_ts(row, 18),
        cancelled_at_utc: get_opt_ts(row, 19),
        suspended_at_utc: get_opt_ts(row, 20),
        last_error: get_opt_text(row, 21),
        summary: get_opt_text(row, 22),
        retry_count: get_i64(row, 23) as i32,
        current_assignment_id: get_opt_text(row, 24),
        is_required: get_opt_bool(row, 25).unwrap_or(true),
        source_trace_id: get_opt_text(row, 26),
        normalized_goal: get_opt_text(row, 27).unwrap_or_else(|| get_text(row, 4)),
        accepted_mode: get_opt_text(row, 28),
        required_capabilities: serde_json::from_value(get_json(row, 29)).unwrap_or_default(),
        latest_attempt_id: get_opt_text(row, 30),
        terminal_category: get_opt_text(row, 31)
            .as_deref()
            .map(parse_terminal_category)
            .transpose()?,
        terminal_reason: get_opt_text(row, 32),
        retry_policy: serde_json::from_value(get_json(row, 33)).unwrap_or_default(),
        final_evidence_json: get_json(row, 34),
        final_summary_json: get_json(row, 35),
    })
}

fn decode_assignment(row: &libsql::Row) -> Result<ControlTaskAssignmentRecord, DatabaseError> {
    Ok(ControlTaskAssignmentRecord {
        assignment_id: get_text(row, 0),
        task_id: get_text(row, 1),
        assignee_type: get_text(row, 2),
        assignee_id: get_text(row, 3),
        status: parse_assignment_status(&get_text(row, 4))?,
        claimed_at_utc: get_opt_ts(row, 5),
        released_at_utc: get_opt_ts(row, 6),
        created_at_utc: get_ts(row, 7),
        updated_at_utc: get_ts(row, 8),
        required_capabilities: serde_json::from_value(get_json(row, 9)).unwrap_or_default(),
        readiness_snapshot_json: get_json(row, 10),
        retry_policy: serde_json::from_value(get_json(row, 11)).unwrap_or_default(),
    })
}

fn decode_attempt(row: &libsql::Row) -> Result<ControlTaskAttemptRecord, DatabaseError> {
    Ok(ControlTaskAttemptRecord {
        attempt_id: get_text(row, 0),
        task_id: get_text(row, 1),
        assignment_id: get_opt_text(row, 2),
        attempt_index: get_i64(row, 3) as i32,
        status: parse_attempt_state(&get_text(row, 4))?,
        started_at_utc: get_ts(row, 5),
        completed_at_utc: get_opt_ts(row, 6),
        failure_code: get_opt_text(row, 7),
        failure_detail: get_opt_text(row, 8),
        retryable: get_opt_bool(row, 9).unwrap_or(false),
        artifacts_json: get_json(row, 10),
        evidence_json: get_json(row, 11),
        created_at_utc: get_ts(row, 12),
        updated_at_utc: get_ts(row, 13),
        terminal_category: get_opt_text(row, 14)
            .as_deref()
            .map(parse_terminal_category)
            .transpose()?,
        recovery_action: get_opt_text(row, 15),
    })
}

fn decode_tree_event(row: &libsql::Row) -> ControlTaskTreeEventRecord {
    ControlTaskTreeEventRecord {
        event_id: get_text(row, 0),
        root_task_id: get_text(row, 1),
        task_id: get_text(row, 2),
        assignment_id: get_opt_text(row, 3),
        attempt_id: get_opt_text(row, 4),
        event_type: get_text(row, 5),
        from_state: get_opt_text(row, 6),
        to_state: get_opt_text(row, 7),
        payload: get_json(row, 8),
        created_at_utc: get_ts(row, 9),
        seq: get_i64(row, 10),
    }
}

const CONTROL_TASK_COLUMNS: &str = "\
    receipt_id, intent_id, task_id, root_task_id, source_system, \
    channel_id, external_thread_id, user_id, project_id, session_id, \
    input_text, attachments_ref_json, interaction_summary, requested_goal, \
    requested_constraints_json, priority_hint, risk_hint, requested_mode, \
    observed_at_utc, observed_at_local, timezone, node_id, status, \
    accepted_by, accepted_at_utc, queue_state, next_action, summary, \
    intent_payload_json, intent_payload_hash, dispatch_request_json, \
    latest_execution_result_json";

const TREE_TASK_COLUMNS: &str = "\
    task_id, root_task_id, parent_task_id, title, goal, status, priority, \
    requested_mode, source_system, channel_id, external_thread_id, user_id, \
    project_id, session_id, node_id, created_at_utc, updated_at_utc, \
    started_at_utc, completed_at_utc, cancelled_at_utc, suspended_at_utc, \
    last_error, summary, retry_count, current_assignment_id, is_required, \
    source_trace_id, normalized_goal, accepted_mode, required_capabilities_json, \
    latest_attempt_id, terminal_category, terminal_reason, retry_policy_json, \
    final_evidence_json, final_summary_json";

async fn next_tree_event_seq(
    conn: &libsql::Connection,
    root_task_id: &str,
) -> Result<i64, DatabaseError> {
    let mut rows = conn
        .query(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM control_task_tree_events WHERE root_task_id = ?1",
            params![root_task_id],
        )
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?;
    let Some(row) = rows
        .next()
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?
    else {
        return Ok(1);
    };
    Ok(get_i64(&row, 0))
}

async fn insert_tree_event(
    conn: &libsql::Connection,
    event: &ControlTaskTreeEventRecord,
) -> Result<(), DatabaseError> {
    let payload_json = encode_json(&event.payload)?;
    let seq = if event.seq > 0 {
        event.seq
    } else {
        next_tree_event_seq(conn, &event.root_task_id).await?
    };
    conn.execute(
        r#"
        INSERT INTO control_task_tree_events (
            event_id, root_task_id, task_id, assignment_id, attempt_id, event_type,
            from_state, to_state, payload_json, created_at_utc, seq
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11
        )
        "#,
        params![
            event.event_id.as_str(),
            event.root_task_id.as_str(),
            event.task_id.as_str(),
            event.assignment_id.as_deref(),
            event.attempt_id.as_deref(),
            event.event_type.as_str(),
            event.from_state.as_deref(),
            event.to_state.as_deref(),
            payload_json,
            fmt_ts(&event.created_at_utc),
            seq,
        ],
    )
    .await
    .map_err(|e| DatabaseError::Query(e.to_string()))?;
    Ok(())
}

#[async_trait]
impl ControlPlaneStore for LibSqlBackend {
    async fn accept_control_task(
        &self,
        task: &ControlTaskRecord,
        accepted_event: &TaskEventRecord,
        root_tree_task: &ControlTreeTaskRecord,
        root_tree_event: &ControlTaskTreeEventRecord,
    ) -> Result<ControlTaskAcceptance, DatabaseError> {
        let conn = self.connect().await?;
        let attachments_ref_json = encode_json(&task.attachments_ref)?;
        let requested_constraints_json = encode_json(&task.requested_constraints)?;
        let intent_payload_json = encode_json(&task.intent_payload)?;
        let dispatch_request_json = encode_dispatch_request(&task.dispatch_request)?;
        let latest_execution_result_json = encode_execution_result(&task.latest_execution_result)?;
        let payload_json = encode_json(&accepted_event.payload)?;

        conn.execute("BEGIN IMMEDIATE", params![])
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

        let result: Result<ControlTaskAcceptance, DatabaseError> = async {
            let mut rows = conn
                .query(
                    &format!(
                        "SELECT {CONTROL_TASK_COLUMNS} FROM control_tasks WHERE intent_id = ?1 LIMIT 1"
                    ),
                    params![task.intent_id.as_str()],
                )
                .await
                .map_err(|e| DatabaseError::Query(e.to_string()))?;
            if let Some(row) = rows
                .next()
                .await
                .map_err(|e| DatabaseError::Query(e.to_string()))?
            {
                let existing = decode_control_task(&row)?;
                return Ok(if existing.intent_payload_hash == task.intent_payload_hash {
                    ControlTaskAcceptance::Existing(existing)
                } else {
                    ControlTaskAcceptance::Conflict(existing)
                });
            }

            conn.execute(
                r#"
                INSERT INTO control_tasks (
                    receipt_id, intent_id, task_id, root_task_id, source_system,
                    channel_id, external_thread_id, user_id, project_id, session_id,
                    input_text, attachments_ref_json, interaction_summary, requested_goal,
                    requested_constraints_json, priority_hint, risk_hint, requested_mode,
                    observed_at_utc, observed_at_local, timezone, node_id, status,
                    accepted_by, accepted_at_utc, queue_state, next_action, summary,
                    intent_payload_json, intent_payload_hash, dispatch_request_json,
                    latest_execution_result_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21, ?22, ?23,
                    ?24, ?25, ?26, ?27, ?28,
                    ?29, ?30, ?31, ?32
                )
                "#,
                params![
                    task.receipt_id.as_str(),
                    task.intent_id.as_str(),
                    task.task_id.as_str(),
                    task.root_task_id.as_str(),
                    task.source_system.as_str(),
                    task.channel_id.as_deref(),
                    task.external_thread_id.as_deref(),
                    task.user_id.as_str(),
                    task.project_id.as_deref(),
                    task.session_id.as_deref(),
                    task.input_text.as_str(),
                    attachments_ref_json,
                    task.interaction_summary.as_deref(),
                    task.requested_goal.as_str(),
                    requested_constraints_json,
                    task.priority_hint.as_deref(),
                    task.risk_hint.as_deref(),
                    task.requested_mode.as_deref(),
                    fmt_ts(&task.observed_at_utc),
                    task.observed_at_local.as_deref(),
                    task.timezone.as_str(),
                    task.node_id.as_deref(),
                    task.status.as_str(),
                    task.accepted_by.as_str(),
                    fmt_ts(&task.accepted_at_utc),
                    task.queue_state.as_str(),
                    task.next_action.as_str(),
                    task.summary.as_str(),
                    intent_payload_json,
                    task.intent_payload_hash.as_str(),
                    dispatch_request_json,
                    latest_execution_result_json,
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

            conn.execute(
                r#"
                INSERT INTO control_task_events (
                    event_id, parent_event_id, task_id, event_type, producer_type,
                    producer_id, seq, attempt, causation_id, correlation_id,
                    observed_at_utc, observed_at_local, timezone, node_id, payload_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14, ?15
                )
                "#,
                params![
                    accepted_event.event_id.as_str(),
                    accepted_event.parent_event_id.as_deref(),
                    accepted_event.task_id.as_str(),
                    accepted_event.event_type.as_str(),
                    accepted_event.producer_type.as_str(),
                    accepted_event.producer_id.as_str(),
                    accepted_event.seq,
                    accepted_event.attempt,
                    accepted_event.causation_id.as_deref(),
                    accepted_event.correlation_id.as_deref(),
                    fmt_ts(&accepted_event.observed_at_utc),
                    accepted_event.observed_at_local.as_deref(),
                    accepted_event.timezone.as_str(),
                    accepted_event.node_id.as_deref(),
                    payload_json,
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

            conn.execute(
                r#"
                INSERT INTO control_tree_tasks (
                    task_id, root_task_id, parent_task_id, title, goal, status, priority,
                    requested_mode, source_system, channel_id, external_thread_id, user_id,
                    project_id, session_id, node_id, created_at_utc, updated_at_utc,
                    started_at_utc, completed_at_utc, cancelled_at_utc, suspended_at_utc,
                    last_error, summary, retry_count, current_assignment_id, is_required,
                    source_trace_id, normalized_goal, accepted_mode, required_capabilities_json,
                    latest_attempt_id, terminal_category, terminal_reason, retry_policy_json,
                    final_evidence_json, final_summary_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25, ?26,
                    ?27, ?28, ?29, ?30,
                    ?31, ?32, ?33, ?34,
                    ?35, ?36
                )
                "#,
                params![
                    root_tree_task.task_id.as_str(),
                    root_tree_task.root_task_id.as_str(),
                    root_tree_task.parent_task_id.as_deref(),
                    root_tree_task.title.as_str(),
                    root_tree_task.goal.as_str(),
                    root_tree_task.status.as_str(),
                    root_tree_task.priority.as_deref(),
                    root_tree_task.requested_mode.as_deref(),
                    root_tree_task.source_system.as_str(),
                    root_tree_task.channel_id.as_deref(),
                    root_tree_task.external_thread_id.as_deref(),
                    root_tree_task.user_id.as_str(),
                    root_tree_task.project_id.as_deref(),
                    root_tree_task.session_id.as_deref(),
                    root_tree_task.node_id.as_deref(),
                    fmt_ts(&root_tree_task.created_at_utc),
                    fmt_ts(&root_tree_task.updated_at_utc),
                    fmt_opt_ts(&root_tree_task.started_at_utc),
                    fmt_opt_ts(&root_tree_task.completed_at_utc),
                    fmt_opt_ts(&root_tree_task.cancelled_at_utc),
                    fmt_opt_ts(&root_tree_task.suspended_at_utc),
                    root_tree_task.last_error.as_deref(),
                    root_tree_task.summary.as_deref(),
                    root_tree_task.retry_count,
                    root_tree_task.current_assignment_id.as_deref(),
                    if root_tree_task.is_required { 1 } else { 0 },
                    root_tree_task.source_trace_id.as_deref(),
                    root_tree_task.normalized_goal.as_str(),
                    root_tree_task.accepted_mode.as_deref(),
                    encode_json(&serde_json::json!(root_tree_task.required_capabilities))?,
                    root_tree_task.latest_attempt_id.as_deref(),
                    root_tree_task.terminal_category.map(|c| c.as_str()),
                    root_tree_task.terminal_reason.as_deref(),
                    encode_retry_policy(&root_tree_task.retry_policy)?,
                    encode_json(&root_tree_task.final_evidence_json)?,
                    encode_json(&root_tree_task.final_summary_json)?,
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

            insert_tree_event(&conn, root_tree_event).await?;

            Ok(ControlTaskAcceptance::Inserted(task.clone()))
        }
        .await;

        match &result {
            Ok(_) => {
                conn.execute("COMMIT", params![])
                    .await
                    .map_err(|e| DatabaseError::Query(e.to_string()))?;
            }
            Err(_) => {
                let _ = conn.execute("ROLLBACK", params![]).await;
            }
        }

        result
    }

    async fn get_control_task_by_intent_id(
        &self,
        intent_id: &str,
    ) -> Result<Option<ControlTaskRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                &format!("SELECT {CONTROL_TASK_COLUMNS} FROM control_tasks WHERE intent_id = ?1"),
                params![intent_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

        match rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            Some(row) => Ok(Some(decode_control_task(&row)?)),
            None => Ok(None),
        }
    }

    async fn list_control_task_events(
        &self,
        task_id: &str,
    ) -> Result<Vec<TaskEventRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                r#"
                SELECT event_id, parent_event_id, task_id, event_type, producer_type,
                       producer_id, seq, attempt, causation_id, correlation_id,
                       observed_at_utc, observed_at_local, timezone, node_id, payload_json
                FROM control_task_events
                WHERE task_id = ?1
                ORDER BY seq ASC, event_id ASC
                "#,
                params![task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

        let mut events = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            events.push(TaskEventRecord {
                event_id: get_text(&row, 0),
                parent_event_id: get_opt_text(&row, 1),
                task_id: get_text(&row, 2),
                event_type: get_text(&row, 3),
                producer_type: get_text(&row, 4),
                producer_id: get_text(&row, 5),
                seq: get_i64(&row, 6),
                attempt: get_i64(&row, 7) as i32,
                causation_id: get_opt_text(&row, 8),
                correlation_id: get_opt_text(&row, 9),
                observed_at_utc: get_ts(&row, 10),
                observed_at_local: get_opt_text(&row, 11),
                timezone: get_text(&row, 12),
                node_id: get_opt_text(&row, 13),
                payload: get_json(&row, 14),
            });
        }
        Ok(events)
    }

    async fn insert_control_tree_task(
        &self,
        task: &ControlTreeTaskRecord,
        event: &ControlTaskTreeEventRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", params![])
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;

        let result: Result<(), DatabaseError> = async {
            conn.execute(
                r#"
                INSERT INTO control_tree_tasks (
                    task_id, root_task_id, parent_task_id, title, goal, status, priority,
                    requested_mode, source_system, channel_id, external_thread_id, user_id,
                    project_id, session_id, node_id, created_at_utc, updated_at_utc,
                    started_at_utc, completed_at_utc, cancelled_at_utc, suspended_at_utc,
                    last_error, summary, retry_count, current_assignment_id, is_required,
                    source_trace_id, normalized_goal, accepted_mode, required_capabilities_json,
                    latest_attempt_id, terminal_category, terminal_reason, retry_policy_json,
                    final_evidence_json, final_summary_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25, ?26,
                    ?27, ?28, ?29, ?30,
                    ?31, ?32, ?33, ?34,
                    ?35, ?36
                )
                "#,
                params![
                    task.task_id.as_str(),
                    task.root_task_id.as_str(),
                    task.parent_task_id.as_deref(),
                    task.title.as_str(),
                    task.goal.as_str(),
                    task.status.as_str(),
                    task.priority.as_deref(),
                    task.requested_mode.as_deref(),
                    task.source_system.as_str(),
                    task.channel_id.as_deref(),
                    task.external_thread_id.as_deref(),
                    task.user_id.as_str(),
                    task.project_id.as_deref(),
                    task.session_id.as_deref(),
                    task.node_id.as_deref(),
                    fmt_ts(&task.created_at_utc),
                    fmt_ts(&task.updated_at_utc),
                    fmt_opt_ts(&task.started_at_utc),
                    fmt_opt_ts(&task.completed_at_utc),
                    fmt_opt_ts(&task.cancelled_at_utc),
                    fmt_opt_ts(&task.suspended_at_utc),
                    task.last_error.as_deref(),
                    task.summary.as_deref(),
                    task.retry_count,
                    task.current_assignment_id.as_deref(),
                    if task.is_required { 1 } else { 0 },
                    task.source_trace_id.as_deref(),
                    task.normalized_goal.as_str(),
                    task.accepted_mode.as_deref(),
                    encode_json(&serde_json::json!(task.required_capabilities))?,
                    task.latest_attempt_id.as_deref(),
                    task.terminal_category.map(|c| c.as_str()),
                    task.terminal_reason.as_deref(),
                    encode_retry_policy(&task.retry_policy)?,
                    encode_json(&task.final_evidence_json)?,
                    encode_json(&task.final_summary_json)?,
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
            insert_tree_event(&conn, event).await
        }
        .await;

        match &result {
            Ok(_) => {
                conn.execute("COMMIT", params![])
                    .await
                    .map_err(|e| DatabaseError::Query(e.to_string()))?;
            }
            Err(_) => {
                let _ = conn.execute("ROLLBACK", params![]).await;
            }
        }
        result
    }

    async fn update_control_tree_task(
        &self,
        task: &ControlTreeTaskRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute(
            r#"
            UPDATE control_tree_tasks
            SET root_task_id = ?2,
                parent_task_id = ?3,
                title = ?4,
                goal = ?5,
                status = ?6,
                priority = ?7,
                requested_mode = ?8,
                source_system = ?9,
                channel_id = ?10,
                external_thread_id = ?11,
                user_id = ?12,
                project_id = ?13,
                session_id = ?14,
                node_id = ?15,
                created_at_utc = ?16,
                updated_at_utc = ?17,
                started_at_utc = ?18,
                completed_at_utc = ?19,
                cancelled_at_utc = ?20,
                suspended_at_utc = ?21,
                last_error = ?22,
                summary = ?23,
                retry_count = ?24,
                current_assignment_id = ?25,
                is_required = ?26,
                source_trace_id = ?27,
                normalized_goal = ?28,
                accepted_mode = ?29,
                required_capabilities_json = ?30,
                latest_attempt_id = ?31,
                terminal_category = ?32,
                terminal_reason = ?33,
                retry_policy_json = ?34,
                final_evidence_json = ?35,
                final_summary_json = ?36
            WHERE task_id = ?1
            "#,
            params![
                task.task_id.as_str(),
                task.root_task_id.as_str(),
                task.parent_task_id.as_deref(),
                task.title.as_str(),
                task.goal.as_str(),
                task.status.as_str(),
                task.priority.as_deref(),
                task.requested_mode.as_deref(),
                task.source_system.as_str(),
                task.channel_id.as_deref(),
                task.external_thread_id.as_deref(),
                task.user_id.as_str(),
                task.project_id.as_deref(),
                task.session_id.as_deref(),
                task.node_id.as_deref(),
                fmt_ts(&task.created_at_utc),
                fmt_ts(&task.updated_at_utc),
                fmt_opt_ts(&task.started_at_utc),
                fmt_opt_ts(&task.completed_at_utc),
                fmt_opt_ts(&task.cancelled_at_utc),
                fmt_opt_ts(&task.suspended_at_utc),
                task.last_error.as_deref(),
                task.summary.as_deref(),
                task.retry_count,
                task.current_assignment_id.as_deref(),
                if task.is_required { 1 } else { 0 },
                task.source_trace_id.as_deref(),
                task.normalized_goal.as_str(),
                task.accepted_mode.as_deref(),
                encode_json(&serde_json::json!(task.required_capabilities))?,
                task.latest_attempt_id.as_deref(),
                task.terminal_category.map(|c| c.as_str()),
                task.terminal_reason.as_deref(),
                encode_retry_policy(&task.retry_policy)?,
                encode_json(&task.final_evidence_json)?,
                encode_json(&task.final_summary_json)?,
            ],
        )
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?;
        Ok(())
    }

    async fn get_control_tree_task(
        &self,
        task_id: &str,
    ) -> Result<Option<ControlTreeTaskRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                &format!("SELECT {TREE_TASK_COLUMNS} FROM control_tree_tasks WHERE task_id = ?1"),
                params![task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        match rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            Some(row) => Ok(Some(decode_tree_task(&row)?)),
            None => Ok(None),
        }
    }

    async fn list_control_tree_tasks(
        &self,
        root_task_id: &str,
    ) -> Result<Vec<ControlTreeTaskRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                &format!(
                    "SELECT {TREE_TASK_COLUMNS} FROM control_tree_tasks WHERE root_task_id = ?1 ORDER BY created_at_utc ASC, task_id ASC"
                ),
                params![root_task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let mut tasks = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            tasks.push(decode_tree_task(&row)?);
        }
        Ok(tasks)
    }

    async fn list_control_tree_tasks_for_dispatcher(
        &self,
        limit: i64,
    ) -> Result<Vec<ControlTreeTaskRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                &format!(
                    r#"
                    SELECT {TREE_TASK_COLUMNS}
                    FROM control_tree_tasks task
                    WHERE task.status IN ('queued', 'running')
                      AND NOT EXISTS (
                          SELECT 1
                          FROM control_tree_tasks child
                          WHERE child.parent_task_id = task.task_id
                      )
                    ORDER BY
                      CASE task.status WHEN 'running' THEN 0 ELSE 1 END,
                      task.updated_at_utc ASC,
                      task.task_id ASC
                    LIMIT ?1
                    "#
                ),
                params![limit],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let mut tasks = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            tasks.push(decode_tree_task(&row)?);
        }
        Ok(tasks)
    }

    async fn insert_control_task_assignment(
        &self,
        assignment: &ControlTaskAssignmentRecord,
        event: &ControlTaskTreeEventRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", params![])
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let result: Result<(), DatabaseError> = async {
            conn.execute(
                r#"
                INSERT INTO control_task_assignments (
                    assignment_id, task_id, assignee_type, assignee_id, status,
                    claimed_at_utc, released_at_utc, created_at_utc, updated_at_utc,
                    required_capabilities_json, readiness_snapshot_json, retry_policy_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12
                )
                "#,
                params![
                    assignment.assignment_id.as_str(),
                    assignment.task_id.as_str(),
                    assignment.assignee_type.as_str(),
                    assignment.assignee_id.as_str(),
                    assignment.status.as_str(),
                    fmt_opt_ts(&assignment.claimed_at_utc),
                    fmt_opt_ts(&assignment.released_at_utc),
                    fmt_ts(&assignment.created_at_utc),
                    fmt_ts(&assignment.updated_at_utc),
                    encode_json(&serde_json::json!(assignment.required_capabilities))?,
                    encode_json(&assignment.readiness_snapshot_json)?,
                    encode_retry_policy(&assignment.retry_policy)?,
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
            insert_tree_event(&conn, event).await
        }
        .await;
        match &result {
            Ok(_) => {
                conn.execute("COMMIT", params![])
                    .await
                    .map_err(|e| DatabaseError::Query(e.to_string()))?;
            }
            Err(_) => {
                let _ = conn.execute("ROLLBACK", params![]).await;
            }
        }
        result
    }

    async fn update_control_task_assignment(
        &self,
        assignment: &ControlTaskAssignmentRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute(
            r#"
            UPDATE control_task_assignments
            SET task_id = ?2,
                assignee_type = ?3,
                assignee_id = ?4,
                status = ?5,
                claimed_at_utc = ?6,
                released_at_utc = ?7,
                created_at_utc = ?8,
                updated_at_utc = ?9,
                required_capabilities_json = ?10,
                readiness_snapshot_json = ?11,
                retry_policy_json = ?12
            WHERE assignment_id = ?1
            "#,
            params![
                assignment.assignment_id.as_str(),
                assignment.task_id.as_str(),
                assignment.assignee_type.as_str(),
                assignment.assignee_id.as_str(),
                assignment.status.as_str(),
                fmt_opt_ts(&assignment.claimed_at_utc),
                fmt_opt_ts(&assignment.released_at_utc),
                fmt_ts(&assignment.created_at_utc),
                fmt_ts(&assignment.updated_at_utc),
                encode_json(&serde_json::json!(assignment.required_capabilities))?,
                encode_json(&assignment.readiness_snapshot_json)?,
                encode_retry_policy(&assignment.retry_policy)?,
            ],
        )
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?;
        Ok(())
    }

    async fn list_control_task_assignments(
        &self,
        task_id: &str,
    ) -> Result<Vec<ControlTaskAssignmentRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                r#"
                SELECT assignment_id, task_id, assignee_type, assignee_id, status,
                       claimed_at_utc, released_at_utc, created_at_utc, updated_at_utc,
                       required_capabilities_json, readiness_snapshot_json, retry_policy_json
                FROM control_task_assignments
                WHERE task_id = ?1
                ORDER BY created_at_utc ASC, assignment_id ASC
                "#,
                params![task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let mut assignments = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            assignments.push(decode_assignment(&row)?);
        }
        Ok(assignments)
    }

    async fn insert_control_task_attempt(
        &self,
        attempt: &ControlTaskAttemptRecord,
        event: &ControlTaskTreeEventRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", params![])
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let result: Result<(), DatabaseError> = async {
            conn.execute(
                r#"
                INSERT INTO control_task_attempts (
                    attempt_id, task_id, assignment_id, attempt_index, status,
                    started_at_utc, completed_at_utc, failure_code, failure_detail,
                    retryable, artifacts_json, evidence_json, created_at_utc, updated_at_utc,
                    terminal_category, recovery_action
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13, ?14,
                    ?15, ?16
                )
                "#,
                params![
                    attempt.attempt_id.as_str(),
                    attempt.task_id.as_str(),
                    attempt.assignment_id.as_deref(),
                    attempt.attempt_index,
                    attempt.status.as_str(),
                    fmt_ts(&attempt.started_at_utc),
                    fmt_opt_ts(&attempt.completed_at_utc),
                    attempt.failure_code.as_deref(),
                    attempt.failure_detail.as_deref(),
                    if attempt.retryable { 1 } else { 0 },
                    encode_json(&attempt.artifacts_json)?,
                    encode_json(&attempt.evidence_json)?,
                    fmt_ts(&attempt.created_at_utc),
                    fmt_ts(&attempt.updated_at_utc),
                    attempt.terminal_category.map(|c| c.as_str()),
                    attempt.recovery_action.as_deref(),
                ],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
            insert_tree_event(&conn, event).await
        }
        .await;
        match &result {
            Ok(_) => {
                conn.execute("COMMIT", params![])
                    .await
                    .map_err(|e| DatabaseError::Query(e.to_string()))?;
            }
            Err(_) => {
                let _ = conn.execute("ROLLBACK", params![]).await;
            }
        }
        result
    }

    async fn update_control_task_attempt(
        &self,
        attempt: &ControlTaskAttemptRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute(
            r#"
            UPDATE control_task_attempts
            SET task_id = ?2,
                assignment_id = ?3,
                attempt_index = ?4,
                status = ?5,
                started_at_utc = ?6,
                completed_at_utc = ?7,
                failure_code = ?8,
                failure_detail = ?9,
                retryable = ?10,
                artifacts_json = ?11,
                evidence_json = ?12,
                created_at_utc = ?13,
                updated_at_utc = ?14,
                terminal_category = ?15,
                recovery_action = ?16
            WHERE attempt_id = ?1
            "#,
            params![
                attempt.attempt_id.as_str(),
                attempt.task_id.as_str(),
                attempt.assignment_id.as_deref(),
                attempt.attempt_index,
                attempt.status.as_str(),
                fmt_ts(&attempt.started_at_utc),
                fmt_opt_ts(&attempt.completed_at_utc),
                attempt.failure_code.as_deref(),
                attempt.failure_detail.as_deref(),
                if attempt.retryable { 1 } else { 0 },
                encode_json(&attempt.artifacts_json)?,
                encode_json(&attempt.evidence_json)?,
                fmt_ts(&attempt.created_at_utc),
                fmt_ts(&attempt.updated_at_utc),
                attempt.terminal_category.map(|c| c.as_str()),
                attempt.recovery_action.as_deref(),
            ],
        )
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?;
        Ok(())
    }

    async fn list_control_task_attempts(
        &self,
        task_id: &str,
    ) -> Result<Vec<ControlTaskAttemptRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                r#"
                SELECT attempt_id, task_id, assignment_id, attempt_index, status,
                       started_at_utc, completed_at_utc, failure_code, failure_detail,
                       retryable, artifacts_json, evidence_json, created_at_utc, updated_at_utc,
                       terminal_category, recovery_action
                FROM control_task_attempts
                WHERE task_id = ?1
                ORDER BY attempt_index ASC, attempt_id ASC
                "#,
                params![task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let mut attempts = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            attempts.push(decode_attempt(&row)?);
        }
        Ok(attempts)
    }

    async fn append_control_task_tree_event(
        &self,
        event: &ControlTaskTreeEventRecord,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", params![])
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let result = insert_tree_event(&conn, event).await;
        match &result {
            Ok(_) => {
                conn.execute("COMMIT", params![])
                    .await
                    .map_err(|e| DatabaseError::Query(e.to_string()))?;
            }
            Err(_) => {
                let _ = conn.execute("ROLLBACK", params![]).await;
            }
        }
        result
    }

    async fn list_control_task_tree_events(
        &self,
        root_task_id: &str,
    ) -> Result<Vec<ControlTaskTreeEventRecord>, DatabaseError> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                r#"
                SELECT event_id, root_task_id, task_id, assignment_id, attempt_id, event_type,
                       from_state, to_state, payload_json, created_at_utc, seq
                FROM control_task_tree_events
                WHERE root_task_id = ?1
                ORDER BY seq ASC, event_id ASC
                "#,
                params![root_task_id],
            )
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?;
        let mut events = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|e| DatabaseError::Query(e.to_string()))?
        {
            events.push(decode_tree_event(&row));
        }
        Ok(events)
    }

    async fn update_control_task_record_from_tree(
        &self,
        task_id: &str,
        status: &str,
        queue_state: &str,
        next_action: &str,
        summary: &str,
        latest_execution_result: &Option<ExecutionResult>,
    ) -> Result<(), DatabaseError> {
        let conn = self.connect().await?;
        conn.execute(
            r#"
            UPDATE control_tasks
            SET status = ?2,
                queue_state = ?3,
                next_action = ?4,
                summary = ?5,
                latest_execution_result_json = ?6
            WHERE task_id = ?1
            "#,
            params![
                task_id,
                status,
                queue_state,
                next_action,
                summary,
                encode_execution_result(latest_execution_result)?,
            ],
        )
        .await
        .map_err(|e| DatabaseError::Query(e.to_string()))?;
        Ok(())
    }
}
