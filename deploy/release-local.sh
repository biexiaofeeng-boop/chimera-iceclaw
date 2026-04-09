#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

REPO_ROOT="$(deploy_repo_root)"
RELEASES_DIR="$(deploy_releases_dir)"
CURRENT_LINK="${RELEASES_DIR}/current"
PREVIOUS_LINK="${RELEASES_DIR}/previous"
candidate_binary=""
skip_build="false"
skip_smoke="false"
allow_dirty="false"
auto_rollback="false"

usage() {
  cat <<EOF
Usage:
  bash deploy/release-local.sh
  bash deploy/release-local.sh --skip-build
  bash deploy/release-local.sh --binary /abs/path/to/ironclaw
  bash deploy/release-local.sh --auto-rollback

Flow:
  1. build immutable binary snapshot
  2. restart service against that snapshot
  3. run control-plane smoke
  4. update current/previous release symlinks
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build)
      skip_build="true"
      shift
      ;;
    --skip-smoke)
      skip_smoke="true"
      shift
      ;;
    --allow-dirty)
      allow_dirty="true"
      shift
      ;;
    --auto-rollback)
      auto_rollback="true"
      shift
      ;;
    --binary)
      candidate_binary="${2:-}"
      if [ -z "${candidate_binary}" ]; then
        echo "ERROR: --binary requires a value"
        exit 1
      fi
      shift 2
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

deploy_prepare_runtime_dirs

if [ "${allow_dirty}" != "true" ] && [ -n "$(git -C "${REPO_ROOT}" status --short)" ]; then
  echo "ERROR: worktree is dirty; commit or stash changes first, or pass --allow-dirty"
  exit 1
fi

current_binary="$(deploy_current_binary_path)"
previous_release="$(readlink "${CURRENT_LINK}" 2>/dev/null || true)"

if [ -z "${candidate_binary}" ]; then
  if [ "${skip_build}" = "true" ]; then
    candidate_binary="$(readlink "${RELEASES_DIR}/latest-build" 2>/dev/null || true)"
    if [ -z "${candidate_binary}" ]; then
      echo "ERROR: no latest-build snapshot found; run without --skip-build first"
      exit 1
    fi
  else
    candidate_binary="$("${SCRIPT_DIR}/build-local.sh" --print-snapshot-path)"
  fi
fi

if [ ! -x "${candidate_binary}" ]; then
  echo "ERROR: candidate binary is not executable: ${candidate_binary}"
  exit 1
fi

echo "==> Releasing binary"
echo "candidate_binary=${candidate_binary}"
echo "previous_binary=${current_binary}"

if ! bash "${SCRIPT_DIR}/macos-service.sh" restart --binary "${candidate_binary}"; then
  echo "ERROR: service restart failed"
  exit 1
fi

if [ "${skip_smoke}" != "true" ]; then
  if ! bash "${SCRIPT_DIR}/smoke-controlplane.sh"; then
    echo "ERROR: smoke failed"
    if [ "${auto_rollback}" = "true" ] && [ -n "${previous_release}" ] && [ -x "${previous_release}" ]; then
      echo "==> Auto-rollback to ${previous_release}"
      bash "${SCRIPT_DIR}/macos-service.sh" restart --binary "${previous_release}"
      bash "${SCRIPT_DIR}/smoke-controlplane.sh" || true
    fi
    exit 1
  fi
fi

if [ -n "${previous_release}" ] && [ "${previous_release}" != "${candidate_binary}" ]; then
  ln -sfn "${previous_release}" "${PREVIOUS_LINK}"
fi
ln -sfn "${candidate_binary}" "${CURRENT_LINK}"

echo ""
echo "Release complete"
echo "current=${candidate_binary}"
if [ -L "${PREVIOUS_LINK}" ]; then
  echo "previous=$(readlink "${PREVIOUS_LINK}")"
fi
