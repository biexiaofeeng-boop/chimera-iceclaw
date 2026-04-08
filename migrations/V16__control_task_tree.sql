-- Light durable task tree for control-plane execution tracking.

CREATE TABLE control_tree_tasks (
    task_id TEXT PRIMARY KEY,
    root_task_id TEXT NOT NULL,
    parent_task_id TEXT REFERENCES control_tree_tasks(task_id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    status TEXT NOT NULL,
    priority TEXT,
    requested_mode TEXT,
    source_system TEXT NOT NULL,
    channel_id TEXT,
    external_thread_id TEXT,
    user_id TEXT NOT NULL,
    project_id TEXT,
    session_id TEXT,
    node_id TEXT,
    created_at_utc TIMESTAMPTZ NOT NULL,
    updated_at_utc TIMESTAMPTZ NOT NULL,
    started_at_utc TIMESTAMPTZ,
    completed_at_utc TIMESTAMPTZ,
    cancelled_at_utc TIMESTAMPTZ,
    suspended_at_utc TIMESTAMPTZ,
    last_error TEXT,
    summary TEXT,
    retry_count INTEGER NOT NULL DEFAULT 0,
    current_assignment_id TEXT,
    is_required BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE INDEX idx_control_tree_tasks_root ON control_tree_tasks(root_task_id, created_at_utc);
CREATE INDEX idx_control_tree_tasks_parent ON control_tree_tasks(parent_task_id);
CREATE INDEX idx_control_tree_tasks_status ON control_tree_tasks(status);

CREATE TABLE control_task_assignments (
    assignment_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES control_tree_tasks(task_id) ON DELETE CASCADE,
    assignee_type TEXT NOT NULL,
    assignee_id TEXT NOT NULL,
    status TEXT NOT NULL,
    claimed_at_utc TIMESTAMPTZ,
    released_at_utc TIMESTAMPTZ,
    created_at_utc TIMESTAMPTZ NOT NULL,
    updated_at_utc TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_control_task_assignments_task ON control_task_assignments(task_id, created_at_utc);
CREATE INDEX idx_control_task_assignments_status ON control_task_assignments(status);

CREATE TABLE control_task_attempts (
    attempt_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES control_tree_tasks(task_id) ON DELETE CASCADE,
    assignment_id TEXT REFERENCES control_task_assignments(assignment_id) ON DELETE SET NULL,
    attempt_index INTEGER NOT NULL,
    status TEXT NOT NULL,
    started_at_utc TIMESTAMPTZ NOT NULL,
    completed_at_utc TIMESTAMPTZ,
    failure_code TEXT,
    failure_detail TEXT,
    retryable BOOLEAN NOT NULL DEFAULT FALSE,
    artifacts_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    evidence_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at_utc TIMESTAMPTZ NOT NULL,
    updated_at_utc TIMESTAMPTZ NOT NULL,
    UNIQUE (task_id, attempt_index)
);

CREATE INDEX idx_control_task_attempts_task ON control_task_attempts(task_id, attempt_index);
CREATE INDEX idx_control_task_attempts_status ON control_task_attempts(status);

CREATE TABLE control_task_tree_events (
    event_id TEXT PRIMARY KEY,
    root_task_id TEXT NOT NULL,
    task_id TEXT NOT NULL REFERENCES control_tree_tasks(task_id) ON DELETE CASCADE,
    assignment_id TEXT REFERENCES control_task_assignments(assignment_id) ON DELETE SET NULL,
    attempt_id TEXT REFERENCES control_task_attempts(attempt_id) ON DELETE SET NULL,
    event_type TEXT NOT NULL,
    from_state TEXT,
    to_state TEXT,
    payload_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at_utc TIMESTAMPTZ NOT NULL,
    seq BIGINT NOT NULL,
    UNIQUE (root_task_id, seq)
);

CREATE INDEX idx_control_task_tree_events_root ON control_task_tree_events(root_task_id, seq);
CREATE INDEX idx_control_task_tree_events_task ON control_task_tree_events(task_id, seq);
