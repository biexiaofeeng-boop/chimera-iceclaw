#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

BASE_URL="${BASE_URL:-$(deploy_gateway_base_url)}"
AUTH_TOKEN="${AUTH_TOKEN:-$(deploy_gateway_token)}"
INTENT_ID="${INTENT_ID:-intent-controlplane-smoke-$(date '+%Y%m%d-%H%M%S')}"
PROJECT_ID="${PROJECT_ID:-chimera-core-prod}"
NODE_ID="${NODE_ID:-chimera-core-smoke}"
STRICT_RUNTIME_OK="${STRICT_RUNTIME_OK:-false}"
KEEP_TMP="${KEEP_TMP:-false}"

usage() {
  cat <<EOF
Usage:
  bash deploy/smoke-controlplane.sh
  AUTH_TOKEN=xxx BASE_URL=http://127.0.0.1:3000 bash deploy/smoke-controlplane.sh
  STRICT_RUNTIME_OK=true bash deploy/smoke-controlplane.sh

Checks:
  - GET /api/gateway/status
  - GET /api/runtime/health
  - GET /v1/models
  - POST /api/control/tasks/accept
  - POST /api/controlplane/task-intents
  - GET /api/control/tasks/{task_id}/tree
  - GET /api/controlplane/tasks/{task_id}/tree
EOF
}

if [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi

if ! command -v jq >/dev/null 2>&1; then
  echo "ERROR: jq is required"
  exit 1
fi

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/chimera-iceclaw-smoke.XXXXXX")"
cleanup() {
  if [ "${KEEP_TMP}" = "true" ]; then
    echo "tmp_dir=${tmp_dir}"
    return
  fi
  rm -rf "${tmp_dir}"
}
trap cleanup EXIT

auth_header="Authorization: Bearer ${AUTH_TOKEN}"

echo "==> Precheck: gateway"
curl -fsS -H "${auth_header}" "${BASE_URL}/api/gateway/status" \
  | tee "${tmp_dir}/gateway-status.json" \
  | jq '{version, llm_model, enabled_channels}'

echo ""
echo "==> Precheck: runtime"
curl -fsS -H "${auth_header}" "${BASE_URL}/api/runtime/health" \
  | tee "${tmp_dir}/runtime-health.json" \
  | jq '{ok, status, mode, capabilities, supported_tool_hints}'

runtime_ok="$(jq -r '.ok' "${tmp_dir}/runtime-health.json")"
runtime_status="$(jq -r '.status' "${tmp_dir}/runtime-health.json")"
if [ "${STRICT_RUNTIME_OK}" = "true" ] && [ "${runtime_ok}" != "true" ]; then
  echo "ERROR: runtime health is not ok (status=${runtime_status})"
  exit 1
fi

echo ""
echo "==> Precheck: models"
curl -fsS -H "${auth_header}" "${BASE_URL}/v1/models" \
  | tee "${tmp_dir}/models.json" \
  | jq

models_count="$(jq '.data | length' "${tmp_dir}/models.json")"
if [ "${models_count}" -lt 1 ]; then
  echo "ERROR: /v1/models returned no models"
  exit 1
fi

cat > "${tmp_dir}/intent.json" <<JSON
{
  "schema_version": "v1",
  "intent_id": "${INTENT_ID}",
  "source_system": "chimera-core",
  "channel_id": "gateway",
  "external_thread_id": "thread-${INTENT_ID}",
  "user_id": "default",
  "project_id": "${PROJECT_ID}",
  "session_id": "session-${INTENT_ID}",
  "input_text": "请接收这条 control-plane smoke 并返回最小 TaskReceipt。",
  "attachments_ref": [],
  "interaction_summary": "local control-plane smoke",
  "requested_goal": "Accept this task intent and return a stable task receipt.",
  "requested_constraints": {
    "must_return_json": true,
    "smoke_test": true
  },
  "priority_hint": "normal",
  "risk_hint": "low",
  "requested_mode": "worker",
  "observed_at_utc": "2026-04-09T00:00:00Z",
  "observed_at_local": "2026-04-09T08:00:00+08:00",
  "timezone": "Asia/Shanghai",
  "node_id": "${NODE_ID}"
}
JSON

echo ""
echo "==> Canonical accept"
curl -fsS -X POST \
  -H "${auth_header}" \
  -H 'Content-Type: application/json' \
  --data @"${tmp_dir}/intent.json" \
  "${BASE_URL}/api/control/tasks/accept" \
  | tee "${tmp_dir}/accept-canonical.json" \
  | jq '{receipt_id, intent_id, task_id, status, queue_state, next_action}'

echo ""
echo "==> Legacy accept"
curl -fsS -X POST \
  -H "${auth_header}" \
  -H 'Content-Type: application/json' \
  --data @"${tmp_dir}/intent.json" \
  "${BASE_URL}/api/controlplane/task-intents" \
  | tee "${tmp_dir}/accept-legacy.json" \
  | jq '{receipt_id, intent_id, task_id, status, queue_state, next_action}'

canonical_receipt_id="$(jq -r '.receipt_id' "${tmp_dir}/accept-canonical.json")"
legacy_receipt_id="$(jq -r '.receipt_id' "${tmp_dir}/accept-legacy.json")"
canonical_task_id="$(jq -r '.task_id' "${tmp_dir}/accept-canonical.json")"
legacy_task_id="$(jq -r '.task_id' "${tmp_dir}/accept-legacy.json")"

if [ "${canonical_receipt_id}" != "${legacy_receipt_id}" ] || [ "${canonical_task_id}" != "${legacy_task_id}" ]; then
  echo "ERROR: canonical and legacy accept are not idempotent"
  exit 1
fi

echo ""
echo "==> Canonical tree"
curl -fsS -H "${auth_header}" \
  "${BASE_URL}/api/control/tasks/${canonical_task_id}/tree" \
  | tee "${tmp_dir}/tree-canonical.json" \
  | jq '{root_task_id, task_count: (.tasks | length), event_count: (.events | length)}'

echo ""
echo "==> Legacy tree"
curl -fsS -H "${auth_header}" \
  "${BASE_URL}/api/controlplane/tasks/${canonical_task_id}/tree" \
  | tee "${tmp_dir}/tree-legacy.json" \
  | jq '{root_task_id, task_count: (.tasks | length), event_count: (.events | length)}'

root_task_id="$(jq -r '.root_task_id' "${tmp_dir}/tree-canonical.json")"
task_count="$(jq '.tasks | length' "${tmp_dir}/tree-canonical.json")"
event_count="$(jq '.events | length' "${tmp_dir}/tree-canonical.json")"

if [ "${root_task_id}" != "${canonical_task_id}" ]; then
  echo "ERROR: root_task_id does not match task_id"
  exit 1
fi
if [ "${task_count}" -lt 1 ]; then
  echo "ERROR: task tree has no tasks"
  exit 1
fi
if [ "${event_count}" -lt 1 ]; then
  echo "ERROR: task tree has no events"
  exit 1
fi

echo ""
echo "PASS: control-plane smoke completed"
echo "receipt_id=${canonical_receipt_id}"
echo "task_id=${canonical_task_id}"
