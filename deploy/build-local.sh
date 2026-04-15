#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

REPO_ROOT="$(deploy_repo_root)"
TARGET_DIR="$(deploy_resolve_target_dir)"
RELEASES_DIR="$(deploy_releases_dir)"
PRINT_SNAPSHOT_PATH="false"
SKIP_SNAPSHOT="false"

usage() {
  cat <<EOF
Usage:
  bash deploy/build-local.sh
  bash deploy/build-local.sh --print-snapshot-path
  bash deploy/build-local.sh --skip-snapshot

Behavior:
  - runs cargo build using the canonical target dir
  - stores an immutable binary snapshot under ~/.ironclaw/releases/
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --print-snapshot-path)
      PRINT_SNAPSHOT_PATH="true"
      shift
      ;;
    --skip-snapshot)
      SKIP_SNAPSHOT="true"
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

deploy_prepare_runtime_dirs
mkdir -p "${RELEASES_DIR}"

echo "==> cargo build" >&2
(
  cd "${REPO_ROOT}"
  CARGO_TARGET_DIR="${TARGET_DIR}" cargo build
)

binary_path="$(deploy_default_binary_path)"
if [ ! -x "${binary_path}" ]; then
  echo "ERROR: built binary not found at ${binary_path}"
  exit 1
fi

if [ "${SKIP_SNAPSHOT}" = "true" ]; then
  if [ "${PRINT_SNAPSHOT_PATH}" = "true" ]; then
    printf '%s\n' "${binary_path}"
  else
    echo "binary=${binary_path}"
  fi
  exit 0
fi

timestamp="$(date -u '+%Y%m%d-%H%M%S')"
commit_short="$(git -C "${REPO_ROOT}" rev-parse --short HEAD)"
branch_name="$(git -C "${REPO_ROOT}" branch --show-current)"
snapshot_path="${RELEASES_DIR}/ironclaw-${timestamp}-${commit_short}"
metadata_path="${snapshot_path}.meta"

cp "${binary_path}" "${snapshot_path}"
chmod +x "${snapshot_path}"

cat > "${metadata_path}" <<EOF
timestamp_utc=${timestamp}
commit_short=${commit_short}
branch_name=${branch_name}
source_binary=${binary_path}
snapshot_binary=${snapshot_path}
EOF

ln -sfn "${snapshot_path}" "${RELEASES_DIR}/latest-build"

if [ "${PRINT_SNAPSHOT_PATH}" = "true" ]; then
  printf '%s\n' "${snapshot_path}"
else
  echo "snapshot=${snapshot_path}"
  echo "metadata=${metadata_path}"
fi
