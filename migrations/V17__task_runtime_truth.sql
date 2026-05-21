-- S12.A durable task tree runtime truth fields.
-- Additive only: existing S10.D task tree records remain readable.

ALTER TABLE control_tree_tasks
    ADD COLUMN IF NOT EXISTS source_trace_id TEXT,
    ADD COLUMN IF NOT EXISTS normalized_goal TEXT,
    ADD COLUMN IF NOT EXISTS accepted_mode TEXT,
    ADD COLUMN IF NOT EXISTS required_capabilities_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS latest_attempt_id TEXT,
    ADD COLUMN IF NOT EXISTS terminal_category TEXT,
    ADD COLUMN IF NOT EXISTS terminal_reason TEXT,
    ADD COLUMN IF NOT EXISTS retry_policy_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN IF NOT EXISTS final_evidence_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS final_summary_json JSONB NOT NULL DEFAULT '{}'::jsonb;

UPDATE control_tree_tasks
SET normalized_goal = goal
WHERE normalized_goal IS NULL;

CREATE INDEX IF NOT EXISTS idx_control_tree_tasks_terminal
    ON control_tree_tasks(terminal_category)
    WHERE terminal_category IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_control_tree_tasks_latest_attempt
    ON control_tree_tasks(latest_attempt_id)
    WHERE latest_attempt_id IS NOT NULL;

ALTER TABLE control_task_assignments
    ADD COLUMN IF NOT EXISTS required_capabilities_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS readiness_snapshot_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS retry_policy_json JSONB NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE control_task_attempts
    ADD COLUMN IF NOT EXISTS terminal_category TEXT,
    ADD COLUMN IF NOT EXISTS recovery_action TEXT;

CREATE INDEX IF NOT EXISTS idx_control_task_attempts_terminal
    ON control_task_attempts(terminal_category)
    WHERE terminal_category IS NOT NULL;
