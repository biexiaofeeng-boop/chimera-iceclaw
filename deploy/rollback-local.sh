#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

RELEASES_DIR="$(deploy_releases_dir)"
CURRENT_LINK="${RELEASES_DIR}/current"
PREVIOUS_LINK="${RELEASES_DIR}/previous"
target_binary=""
skip_smoke="false"

usage() {
  cat <<EOF
Usage:
  bash deploy/rollback-local.sh
  bash deploy/rollback-local.sh --binary /abs/path/to/ironclaw
  bash deploy/rollback-local.sh --list

Default target:
  - ~/.ironclaw/releases/previous symlink
EOF
}

if [ "${1:-}" = "--list" ]; then
  mkdir -p "${RELEASES_DIR}"
  echo "==> Release snapshots"
  ls -lh "${RELEASES_DIR}"
  exit 0
fi

while [ $# -gt 0 ]; do
  case "$1" in
    --binary)
      target_binary="${2:-}"
      if [ -z "${target_binary}" ]; then
        echo "ERROR: --binary requires a value"
        exit 1
      fi
      shift 2
      ;;
    --skip-smoke)
      skip_smoke="true"
      shift
      ;;
    --help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1"
      usage
      exit 1
      ;;
  esac
done

if [ -z "${target_binary}" ]; then
  target_binary="$(readlink "${PREVIOUS_LINK}" 2>/dev/null || true)"
fi

if [ -z "${target_binary}" ] || [ ! -x "${target_binary}" ]; then
  echo "ERROR: rollback target is not executable"
  exit 1
fi

old_current="$(readlink "${CURRENT_LINK}" 2>/dev/null || true)"

echo "==> Rolling back to ${target_binary}"
bash "${SCRIPT_DIR}/macos-service.sh" restart --binary "${target_binary}"

if [ "${skip_smoke}" != "true" ]; then
  bash "${SCRIPT_DIR}/smoke-controlplane.sh"
fi

if [ -n "${old_current}" ] && [ "${old_current}" != "${target_binary}" ]; then
  ln -sfn "${old_current}" "${PREVIOUS_LINK}"
fi
ln -sfn "${target_binary}" "${CURRENT_LINK}"

echo "Rollback complete"
echo "current=${target_binary}"
