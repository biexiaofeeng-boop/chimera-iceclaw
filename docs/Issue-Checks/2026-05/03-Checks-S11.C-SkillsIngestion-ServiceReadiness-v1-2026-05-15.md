# Checks: S11.C Skills Ingestion and Service Readiness

## Scope

- Repo: `/Users/sourcefire/X-lab/chimera-iceclaw`
- Branch: `codex/s11-c-skills-ingestion-readiness-v1`
- Active armory path for smoke: `/Users/sourcefire/X-lab/chimera-skills`
- Runtime/default armory path remains `/Users/sourcefire/1data/Chimera-Projs/chimera-skills`.

## Acceptance Mapping

| Check | Result | Evidence |
| --- | --- | --- |
| T01 configurable armory path | PASS | `CHIMERA_SKILLS_ARMORY_DIR` and `NANOBOT_ARMORY_DIR` are supported; inspect output includes `active_armory_path`. |
| T02 contract reader | PASS | `registry/skills.index.json` plus referenced `packs/*/skill.yaml` are ingested defensively. |
| T03 readiness model | PASS | `effective`, `degraded`, `unavailable`, `disabled`, `denied`, `unchecked` are represented as typed readiness states. |
| T04 probe abstraction | PASS | `tcp_connect`, `http_get`, and `command` probes are modeled; command probes are blocked unless host allowlist permits them. |
| T05 inspect surface | PASS | `ironclaw skills inspect-shared <skill> --json` emits active armory path, service readiness, fallback, evidence, and contract fields. |
| T06 regression | PASS WITH NOTE | Targeted Rust formatting, `cargo check`, targeted unit tests, and shared-armory smoke passed. Full repo `cargo fmt --check` has pre-existing unrelated formatting drift in historical files. |

## Commands Run

```bash
rustfmt --edition 2024 \
  src/skills/host_ingestion.rs \
  src/skills/mod.rs \
  src/config/skills.rs \
  src/cli/skills.rs
```

Result: PASS.

```bash
cargo check
```

Result: PASS.

```bash
cargo test skills::host_ingestion
```

Result: PASS. `2 passed; 0 failed; 3812 filtered out`.

```bash
CHIMERA_SKILLS_ARMORY_DIR=/Users/sourcefire/X-lab/chimera-skills \
  ./target/debug/ironclaw skills inspect-shared futu-data --json
```

Result: PASS.

Observed key fields:

- `active_armory_path`: `/Users/sourcefire/X-lab/chimera-skills`
- `id`: `futu-data`
- `readiness`: `degraded`
- reason: `required service probes degraded: futu-opend`
- `futu-opend`: `unavailable` because local `127.0.0.1:11111` refused connection
- command probes: `unchecked` with `command probe blocked by host policy`

This is expected for the local development machine when Futu OpenD is not running and no command probe allowlist is configured.

## Residual Risks

- This slice only computes host readiness and inspect output. It does not yet register skill readiness into durable worker scheduling.
- Real service readiness depends on local services such as Futu OpenD actually running.
- Command probes remain host-policy gated through `CHIMERA_SKILLS_COMMAND_PROBE_ALLOWLIST`; no allowlist is stored in `chimera-skills`.
- Full repo `cargo fmt --check` is not used as a gate in this commit because unrelated existing files have formatting drift outside this packet scope.
