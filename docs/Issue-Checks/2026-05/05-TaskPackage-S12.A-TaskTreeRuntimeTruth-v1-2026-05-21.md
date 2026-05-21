# Task Package: S12.A TaskTree Runtime Truth

## Repository

`/Users/sourcefire/X-lab/chimera-iceclaw`

## Recommended Branch

`codex/s12-a-tasktree-runtime-truth-v1`

## Background

S10.D has already added a light durable task tree: task, child relation, assignment, attempt, event, retry, suspend, resume, cancel, and tree query.

S11.C has already added shared `chimera-skills` ingestion and service readiness inspection.

The next step is not to build a heavy UI panel or automatic planner. The next step is to make Iceclaw's task tree become the runtime truth layer for complex execution.

## Objective

Turn the existing light task tree into a trustworthy execution truth ledger.

Iceclaw should be able to answer these questions from durable state, not from prompt memory:

- what is the root task goal?
- what subtasks were created?
- who/what owns each task?
- which capabilities were required and whether they were ready?
- what attempt is currently active?
- what failed, why, and whether it is retryable?
- what was recovered, cancelled, suspended, resumed, or escalated?
- what evidence supports the final summary?

## Product Value

### Short-Term Value

- fewer silent task drops
- clearer task progress under network or worker instability
- final reports become evidence-based instead of prompt-shaped
- `chimera-core` can keep a lighter interaction shell while delegating execution truth to Iceclaw

### Medium-Term Value

- reliable multi-step task handoff
- safer fallback between workers and capabilities
- better debugging for failed complex tasks
- a future task panel can read truth from Iceclaw instead of reconstructing it from chat logs

### Long-Term Value

- durable control plane for multi-agent execution
- reusable execution traces for Foundry raw ingest
- foundation for later dynamic planning, worker marketplace, and cross-node recovery

## Scope

### In Scope

1. task lifecycle hardening
2. assignment truth and owner clarity
3. capability/readiness gate at assignment time
4. retry and recovery policy model
5. event-sourced final summary
6. query/debug surface for current task, root task, child tasks, attempts, events, and terminal reason
7. bridge compatibility with existing `TaskIntent -> TaskReceipt`
8. docs and focused regression checks

### Out of Scope

1. automatic LLM planner
2. heavy DAG scheduler
3. dashboard UI
4. broad worker runtime rewrite
5. automatic Foundry writes
6. memory unification
7. replacing existing fallback execution path

## Design Principle

S12.A should make the current task tree more truthful, not more ambitious.

The correct shape is:

```text
Task Intent
-> Task Tree
-> Assignment
-> Capability / Readiness Gate
-> Attempt
-> Execution Events
-> Retry / Recovery / Suspend / Cancel
-> Evidence-Based Final Summary
-> Optional Receipt Hook
```

## Required Behavior

### 1. Root Task Contract

Each root task should preserve a stable contract:

- root task id
- external trace id if present
- source system, for example `chimera-core`
- normalized user goal
- accepted execution mode
- terminal state
- terminal reason
- final evidence list

The contract must be durable and queryable.

### 2. Subtask Contract

Each subtask should preserve:

- parent task id
- local objective
- owner or assigned worker class
- required capabilities
- readiness snapshot at assignment time
- current lifecycle state
- latest attempt id
- terminal reason if complete or failed

Subtasks may be manually created by the caller or created internally by Iceclaw only when the current implementation already supports it safely. Do not add broad automatic planning in this package.

### 3. Assignment Gate

Before a task/subtask is marked assigned or executable, Iceclaw should record a capability readiness snapshot.

Minimum fields:

- required capability or skill id
- readiness: `effective`, `degraded`, `unavailable`, `disabled`, `denied`, or `unchecked`
- reason
- fallback hint if available
- checked_at timestamp

If readiness is unavailable/denied/disabled, the task should not silently proceed as successful. It should either:

- pick an explicit fallback path
- enter waiting/escalated state
- fail with a clear terminal reason

### 4. Retry and Recovery Policy

Define a typed retry policy instead of ad-hoc string handling.

Minimum fields:

- max attempts
- retryable error categories
- backoff class or delay hint
- fallback owner/capability if configured
- human intervention boundary

Minimum terminal categories:

- `succeeded`
- `failed_non_retryable`
- `failed_retry_exhausted`
- `cancelled_by_user`
- `suspended_by_user`
- `waiting_for_dependency`
- `escalated_for_human`

### 5. Event-Sourced Final Summary

Final summary must be generated from durable events and attempts.

It should include:

- root goal
- final state
- completed subtasks
- failed/skipped subtasks
- retries performed
- capability/readiness problems
- evidence pointers
- remaining manual action if any

If the evidence ledger is insufficient, final summary must say evidence is insufficient instead of claiming completion.

### 6. Query and Debug Surface

Extend or harden existing tree query/debug output so operators can inspect:

- root task metadata
- children
- assignments
- attempts
- readiness snapshots
- event timeline
- terminal reason
- final summary payload if generated

The output should be stable JSON suitable for `chimera-core`, future UI, and manual debugging.

### 7. Bridge Compatibility

Existing `chimera-core -> chimera-iceclaw` bridge behavior must remain compatible.

If Iceclaw is unavailable or S12.A path fails, callers should still be able to fall back to the previous execution path. Do not make S12.A a hard runtime dependency for all tasks.

## Data and Migration Rules

- Schema changes must be additive.
- New persistence behavior must support both libSQL and PostgreSQL.
- Existing task records must remain readable.
- Old root-only task flow must continue working.
- Avoid destructive migrations.

## Risk Controls

| Risk | Control |
| --- | --- |
| Task runtime becomes too heavy | Do not add planner/DAG/UI in S12.A. |
| Prompt summary lies about execution | Generate summary from durable events only. |
| Skill readiness blocks too much | Record readiness snapshot and support explicit degraded/fallback states. |
| Existing bridge regresses | Add compatibility tests and keep old `TaskIntent -> TaskReceipt` path. |
| DB migration breaks runtime | Additive schema only; implement libSQL and PostgreSQL together. |
| Unbounded retries | Typed retry policy with max attempts and terminal reasons. |

## Acceptance Criteria

1. A root-only task still works and produces a compatible receipt.
2. A task with child subtasks can be queried as a tree with assignments, attempts, events, and terminal reasons.
3. A capability/readiness snapshot is recorded before assignment/execution when required capabilities are present.
4. Retry behavior is deterministic and bounded.
5. Suspend/resume/cancel are preserved and visible in task truth output.
6. Final summary is derived from durable facts and does not claim completion without evidence.
7. libSQL and PostgreSQL paths are both implemented for new persistence behavior.
8. Focused tests pass; broader repo-level failures, if any, are documented with scope.

## Deliverables

1. implementation changes in `src/control_plane.rs`, DB backends, bridge/handler surface, and related modules as needed
2. additive migrations if required
3. fixture or unit tests for task truth, retry, readiness gate, and summary generation
4. updated checks document with commands and evidence
5. any API/CLI debug output docs needed by operators
