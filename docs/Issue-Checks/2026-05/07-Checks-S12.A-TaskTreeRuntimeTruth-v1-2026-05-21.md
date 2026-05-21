# Checks: S12.A TaskTree Runtime Truth

## Scope

- Repo: `/Users/sourcefire/X-lab/chimera-iceclaw`
- Branch: `codex/s12-a-tasktree-runtime-truth-v1`
- Package: S12.A TaskTree Runtime Truth

## Pre-Development Baseline

S10.D already provides light task tree primitives.

S11.C already provides shared skill ingestion and readiness inspection.

S12.A should extend these systems; it should not rewrite them.

## Required Command Checks

```bash
cargo fmt --check
```

Result: PASS.

```bash
cargo check
```

Result: PASS.

```bash
cargo test <targeted tasktree/runtime truth tests>
```

Result: PASS.

Command used:

```bash
cargo test control_plane::tests:: --features libsql
```

Evidence: 16 control-plane focused tests passed, including root receipt compatibility, subtask rollup, readiness blocking, readiness start-attempt bypass prevention, retry exhaustion, suspend/resume/cancel, bridge handler compatibility, and final summary persistence/read-query idempotence.

Additional parity check:

```bash
cargo check --no-default-features --features libsql
```

Result: PASS.

If full repo tests are run:

```bash
cargo test
```

Expected: document actual result honestly. If unrelated network/OAuth/DNS/tunnel failures remain, list them separately from S12.A failures.

## Acceptance Mapping Template

| Check | Result | Evidence |
| --- | --- | --- |
| Root-only compatibility | PASS | `accept_task_intent_persists_receipt_dispatch_and_event`, `accept_route_returns_structured_receipt`, and legacy route tests keep `TaskIntent -> TaskReceipt` unchanged. |
| Subtask truth query | PASS | `grandchild_completion_rolls_up_all_ancestors` and `child_fail_retry_and_complete_updates_rollup` verify tree output includes tasks, assignments, attempts, events, latest attempt, terminal fields. |
| Readiness snapshot | PASS | `readiness_blocking_assignment_enters_waiting_truth_state` records capability readiness state/reason/fallback/timestamp on assignment, moves blocked tasks to `waiting`, and verifies `start_attempt` cannot bypass `waiting_for_dependency`. |
| Retry policy | PASS | `child_fail_retry_and_complete_updates_rollup`, `retry_policy_classifies_retry_exhaustion`, and failure classification cover bounded retry, exhaustion, and recovery action. |
| Suspend/resume/cancel | PASS | `suspend_resume_and_cancel_keep_structure` verifies durable transitions and terminal category visibility. |
| Final summary | PASS | `final_summary_is_derived_from_attempt_evidence` verifies final summary is generated from attempts/events/evidence during terminal transition, persisted on root, logged as `task.final_summary`, and not rewritten by repeated `get_task_tree` reads. |
| libSQL parity | PASS | `V17` libSQL migration, backend read/write mapping, `cargo check --no-default-features --features libsql`, and focused libSQL tests passed. |
| PostgreSQL parity | PASS | `migrations/V17__task_runtime_truth.sql`, PostgreSQL Store read/write mapping, and default `cargo check` passed. |
| Bridge fallback | PASS | No hard runtime dependency added; existing accept routes still return receipt or structured control-store errors, preserving caller fallback behavior. |

## Implementation Notes

- Extended existing S10.D records instead of adding a duplicate model:
  - `control_tree_tasks`: source trace, normalized goal, accepted mode, required capabilities, latest attempt, terminal category/reason, retry policy, final evidence, final summary.
  - `control_task_assignments`: required capabilities, readiness snapshot, retry policy.
  - `control_task_attempts`: terminal category and recovery action.
- Added typed S12.A contracts in `src/control_plane.rs`:
  - `CapabilityReadiness`
  - `CapabilityReadinessSnapshot`
  - `RetryPolicy`
  - `ControlTerminalCategory`
  - `ControlFinalSummary`
- Assignment gate behavior:
  - provided readiness snapshots are persisted with the assignment
  - missing snapshots for required capabilities become `unchecked`
  - `unavailable`, `disabled`, or `denied` moves the task to `waiting` with terminal category `waiting_for_dependency`
  - degraded/effective/unchecked snapshots are recorded without claiming success by narrative memory
- Final summaries are derived from durable tasks, assignments, attempts, events, readiness snapshots, and evidence JSON. If evidence is missing for a succeeded attempt, the summary marks `evidence_sufficient=false`.
- Final summary persistence happens on terminal transition/refresh. `get_task_tree` is read-only for summaries and only deserializes the root task's existing `final_summary_json`, avoiding audit churn from regenerated timestamps.
- `start_attempt` rejects tasks blocked as `waiting_for_dependency`; callers must recheck/retry readiness instead of forcing a waiting task into running.
- Scope boundaries respected: no automatic planner, no heavy DAG scheduler, no UI, no Foundry writes, no replacement of existing execution path.

## Manual Smoke Suggestions

1. Create a root-only task and verify receipt compatibility.
2. Create a root task with two child tasks, one success and one failed/retried success.
3. Create a task requiring a service-backed skill that is unavailable and verify readiness is recorded.
4. Suspend and resume a running/waiting task.
5. Cancel a task and verify no later attempt marks it succeeded.
6. Query the task tree and confirm the final summary matches durable events.

## Rollback Notes

S12.A should be safe to roll back because schema changes must be additive and old root-only task flow remains available.

If runtime behavior is unstable:

- disable S12.A assignment/readiness gate through config if implemented
- continue using old `TaskIntent -> TaskReceipt` bridge path
- keep existing task records readable

## Residual Risks To Review After Development

- readiness policy currently blocks only `unavailable`, `disabled`, and `denied`; production traces may decide whether `unchecked` should block specific high-risk modes
- final summary format is compact JSON but may still need trimming if very large evidence arrays are stored
- retry categories use caller-provided or failure-code categories; real traces may require a richer taxonomy
- future UI/task panel should wait until S12.A truth output is stable

## Merge Readiness

Ready to merge from the S12.A slice perspective. The changes are additive, old root-only receipts remain compatible, and both default/PostgreSQL compile and libSQL-only compile paths pass.
