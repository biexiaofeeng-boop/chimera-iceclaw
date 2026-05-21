# Task Cards: S12.A TaskTree Runtime Truth

## T01: Existing Runtime Inventory

Inspect current S10.D task tree implementation and document exact existing APIs, DB tables, state enums, and query handlers.

Acceptance:

- no duplicate model is introduced
- implementation plan extends existing S10.D paths
- inventory notes are added to checks or implementation notes

## T02: Root Task Truth Contract

Harden root task metadata and terminal fields.

Required fields or equivalent representation:

- root task id
- source trace id
- source system
- normalized goal
- accepted mode
- terminal state
- terminal reason
- final evidence pointers

Acceptance:

- root-only task still works
- old receipt compatibility is preserved
- missing optional fields do not break older records

## T03: Subtask and Assignment Truth

Ensure child/subtask records expose objective, owner, required capabilities, current state, latest attempt, and terminal reason.

Acceptance:

- child task query returns assignment and state clearly
- owner is not ambiguous
- unassigned/waiting states are explicit

## T04: Capability Readiness Snapshot at Assignment

Integrate S11.C readiness model into task assignment truth.

Acceptance:

- assignment records readiness snapshot for required skills/capabilities
- readiness snapshot includes state, reason, fallback, and timestamp
- unavailable/denied/disabled capability does not silently produce successful execution

## T05: Retry and Recovery Policy

Add typed retry/recovery policy and deterministic transition rules.

Minimum behavior:

- max attempts
- retryable vs non-retryable classification
- retry exhausted terminal reason
- fallback/escalation boundary

Acceptance:

- fail then retry success is tested
- retry exhaustion is tested
- non-retryable failure does not loop

## T06: Event-Sourced Final Summary

Generate final summary from durable task events and attempt records.

Acceptance:

- summary includes completed subtasks, failed subtasks, retries, readiness issues, evidence, and remaining action
- summary says evidence is insufficient when event facts are insufficient
- no summary path depends only on LLM narrative memory

## T07: Query and Debug Output

Extend tree query/debug output for runtime truth inspection.

Acceptance:

- JSON includes root, children, assignments, attempts, readiness snapshots, event timeline, terminal reason, and final summary if present
- output is stable enough for `chimera-core` and future UI consumption

## T08: Bridge Compatibility Smoke

Verify existing `TaskIntent -> TaskReceipt` bridge still works.

Acceptance:

- old root-only task path passes
- Iceclaw unavailable/failure fallback path remains documented and intact
- no hard dependency is introduced for every `chimera-core` interaction

## T09: Persistence Parity

Implement new persistence behavior in both libSQL and PostgreSQL.

Acceptance:

- additive migration only
- libSQL tests or smoke pass
- PostgreSQL implementation compiles and follows DB trait parity

## T10: Focused Regression Tests

Add narrow tests for:

- root-only success
- child success
- readiness unavailable -> waiting/fail/escalate
- retry success
- retry exhausted
- suspend/resume
- cancel
- final summary from durable events

Acceptance:

- targeted tests pass
- full repo test status is documented honestly if unrelated failures remain

## T11: Docs and Checks

Update project docs and checks.

Acceptance:

- checks document records commands run and results
- residual risks are documented
- rollout and rollback notes are included
