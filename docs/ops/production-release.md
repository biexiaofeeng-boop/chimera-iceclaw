# Chimera Iceclaw Production Release

## Goal

This repo uses a single-machine production release flow:

1. build an immutable binary snapshot
2. restart the local service against that snapshot
3. run control-plane smoke
4. keep `current` / `previous` release pointers for rollback

The production baseline repo is:

- `/Users/sourcefire/X-lab/chimera-iceclaw`

The runtime state lives under:

- `~/.ironclaw/.env`
- `~/.ironclaw/logs/`
- `~/.ironclaw/run/`
- `~/.ironclaw/releases/`

## Script Entry Points

### Build

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/build-local.sh
```

What it does:

- runs `cargo build`
- writes the binary to the canonical target dir
- snapshots that binary into `~/.ironclaw/releases/`
- updates `~/.ironclaw/releases/latest-build`

### Smoke

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/smoke-controlplane.sh
```

What it checks:

- `GET /api/gateway/status`
- `GET /api/runtime/health`
- `GET /v1/models`
- `POST /api/control/tasks/accept`
- `POST /api/controlplane/task-intents`
- `GET /api/control/tasks/{task_id}/tree`
- `GET /api/controlplane/tasks/{task_id}/tree`

By default, runtime `degraded` is allowed. If you want a strict runtime gate:

```bash
STRICT_RUNTIME_OK=true bash deploy/smoke-controlplane.sh
```

### Release

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/release-local.sh
```

What it does:

1. builds a fresh immutable snapshot
2. restarts `chimera-iceclaw` against that snapshot
3. runs smoke
4. updates:
   - `~/.ironclaw/releases/current`
   - `~/.ironclaw/releases/previous`

Useful variants:

```bash
bash deploy/release-local.sh --skip-build
bash deploy/release-local.sh --auto-rollback
bash deploy/release-local.sh --allow-dirty
```

### Rollback

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/rollback-local.sh
```

Default rollback target:

- `~/.ironclaw/releases/previous`

To inspect snapshots first:

```bash
bash deploy/rollback-local.sh --list
```

To rollback to a specific binary:

```bash
bash deploy/rollback-local.sh --binary /Users/sourcefire/.ironclaw/releases/ironclaw-YYYYMMDD-HHMMSS-abcdef12
```

## Service Script

The macOS service helper is:

```bash
bash deploy/macos-service.sh start --build
bash deploy/macos-service.sh restart
bash deploy/macos-service.sh restart --binary /abs/path/to/ironclaw
bash deploy/macos-service.sh status
bash deploy/macos-service.sh logs 120
```

Notes:

- `--binary` is the canonical way to run a release snapshot or rollback target.
- the script manages the process through `launchctl`, not a transient `nohup`.
- the launch agent plist is written to `~/Library/LaunchAgents/com.chimera-iceclaw.daemon.plist`.
- the script waits for gateway readiness instead of only sleeping 2 seconds.
- the active binary path is recorded in `~/.ironclaw/run/ironclaw.binary_path`.

## CI

The dedicated CI entry is:

- `.github/workflows/control-plane-ops-ci.yml`

It runs:

```bash
bash deploy/ci-controlplane.sh
```

That script performs:

- `cargo fmt --check`
- bash syntax checks for deploy scripts
- focused control-plane lib tests
- `cargo build --no-default-features --features libsql`

## Recommended Release Routine

### 1. Local verification

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/ci-controlplane.sh
```

### 2. Production release

```bash
cd /Users/sourcefire/X-lab/chimera-iceclaw
bash deploy/release-local.sh
```

### 3. Cross-repo smoke

From `chimera-core-prod`, run the canonical integration script after release.

## Known Caveats

- `runtime/health` may show `degraded` when Docker is not running.
- if the runtime plane is part of the release gate, start Docker before smoke.
- this release flow is for the local single-machine production baseline. It does not yet replace Linux/systemd/container deployment paths.
