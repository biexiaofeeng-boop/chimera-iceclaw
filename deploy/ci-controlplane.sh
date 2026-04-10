#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

REPO_ROOT="$(deploy_repo_root)"
TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/chimera-iceclaw-ci-target}"

echo "==> cargo fmt --check"
(
  cd "${REPO_ROOT}"
  cargo fmt --check -- src/control_plane.rs
)

echo ""
echo "==> bash syntax checks"
bash -n "${SCRIPT_DIR}/common.sh"
bash -n "${SCRIPT_DIR}/macos-service.sh"
bash -n "${SCRIPT_DIR}/build-local.sh"
bash -n "${SCRIPT_DIR}/smoke-controlplane.sh"
bash -n "${SCRIPT_DIR}/release-local.sh"
bash -n "${SCRIPT_DIR}/rollback-local.sh"

echo ""
echo "==> control-plane lib tests"
(
  cd "${REPO_ROOT}"
  CARGO_TARGET_DIR="${TARGET_DIR}" \
    cargo test --lib --no-default-features --features libsql control_plane -- --nocapture
)

echo ""
echo "==> libsql build"
(
  cd "${REPO_ROOT}"
  CARGO_TARGET_DIR="${TARGET_DIR}" \
    cargo build --no-default-features --features libsql
)
