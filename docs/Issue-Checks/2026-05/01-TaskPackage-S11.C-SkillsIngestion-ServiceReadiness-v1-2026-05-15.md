# Task Package: S11.C Skills Ingestion and Service Readiness

## Repository

`/Users/sourcefire/X-lab/chimera-iceclaw`

## Objective

Prepare `chimera-iceclaw` to consume the shared `chimera-skills` armory as a Rust host. Iceclaw should build its own capability/readiness view from the shared manifests and index without depending on `chimera-core` Python implementation code.

## Scope

Iceclaw owns:

- Rust contract reader
- normalized capability/readiness model
- probe abstraction
- inspect/explain surface
- eventual worker/control-plane registration

Iceclaw does not own:

- `chimera-skills` schema source of truth
- Python host behavior
- automatic service startup in this slice

## Required Work

1. Read `registry/skills.index.json` and `packs/*/skill.yaml` from a configured armory path.
2. Normalize skill metadata needed by the control plane.
3. Model readiness states: `effective`, `degraded`, `unavailable`, `disabled`, `denied`, `unchecked`.
4. Prepare service probe abstraction for `tcp_connect`, `http_get`, and `command`.
5. Keep command probes policy-gated or allowlisted.
6. Expose JSON/CLI inspect output for skill readiness.

## Acceptance

- Iceclaw can inspect the shared armory path independently.
- Iceclaw can produce stable readiness records without running `chimera-core`.
- service-backed skills can be represented as unavailable/degraded/effective.
- cargo format/build/tests pass.
