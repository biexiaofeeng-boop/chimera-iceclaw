#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"
REPO_ROOT="$(deploy_repo_root)"

GATEWAY_BASE="${GATEWAY_BASE:-$(deploy_gateway_base_url)}"
AUTH_TOKEN="${AUTH_TOKEN:-$(deploy_gateway_token)}"
SKIP_BUILD="${SKIP_BUILD:-false}"
SKIP_HTTP="${SKIP_HTTP:-false}"

usage() {
  cat <<EOF
Usage:
  bash deploy/pre_release_check.sh
  SKIP_BUILD=true bash deploy/pre_release_check.sh
  AUTH_TOKEN=xxx GATEWAY_BASE=http://127.0.0.1:3000 bash deploy/pre_release_check.sh

Checks:
  - current git branch / commit / remotes
  - cargo build + immutable snapshot (unless SKIP_BUILD=true)
  - macOS service status script
  - control-plane smoke script
EOF
}

if [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi

echo "==> Repo baseline"
echo "repo: ${REPO_ROOT}"
echo "branch: $(git -C "${REPO_ROOT}" branch --show-current)"
echo "commit: $(git -C "${REPO_ROOT}" rev-parse HEAD)"
git -C "${REPO_ROOT}" remote -v
echo ""

if [ "${SKIP_BUILD}" != "true" ]; then
  echo "==> build-local"
  bash "${SCRIPT_DIR}/build-local.sh"
  echo ""
fi

echo "==> Service status"
(
  cd "${REPO_ROOT}"
  bash deploy/macos-service.sh status
)
echo ""

if [ "${SKIP_HTTP}" != "true" ]; then
  echo "==> control-plane smoke"
  AUTH_TOKEN="${AUTH_TOKEN}" BASE_URL="${GATEWAY_BASE}" \
    bash "${SCRIPT_DIR}/smoke-controlplane.sh"
fi
