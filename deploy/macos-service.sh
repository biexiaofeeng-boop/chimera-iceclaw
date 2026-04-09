#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/common.sh"

REPO_ROOT="$(deploy_repo_root)"
BASE_DIR="$(deploy_base_dir)"
RUN_DIR="$(deploy_run_dir)"
LOG_DIR="$(deploy_log_dir)"
PID_FILE="$(deploy_pid_file)"
CURRENT_LOG="$(deploy_current_log)"
BINARY_PATH_FILE="$(deploy_binary_path_file)"
DEFAULT_RUST_LOG="${RUST_LOG:-ironclaw=info}"
SERVICE_LABEL="${CHIMERA_ICECLAW_SERVICE_LABEL:-chimera-iceclaw}"
LEGACY_LABEL="${IRONCLAW_LEGACY_LABEL:-ironclaw}"
LAUNCHCTL_LABEL="${CHIMERA_ICECLAW_LAUNCHCTL_LABEL:-com.chimera-iceclaw.daemon}"
LAUNCH_AGENT_DIR="${HOME}/Library/LaunchAgents"
PLIST_PATH="${LAUNCH_AGENT_DIR}/${LAUNCHCTL_LABEL}.plist"
LAUNCHCTL_DOMAIN="gui/$(id -u)"
STARTUP_TIMEOUT_SECS="${STARTUP_TIMEOUT_SECS:-45}"
STARTUP_POLL_INTERVAL_SECS="${STARTUP_POLL_INTERVAL_SECS:-1}"

usage() {
  cat <<'EOF'
Usage:
  bash deploy/macos-service.sh start [--build] [--binary /abs/path/to/ironclaw]
  bash deploy/macos-service.sh stop
  bash deploy/macos-service.sh restart [--build] [--binary /abs/path/to/ironclaw]
  bash deploy/macos-service.sh status
  bash deploy/macos-service.sh logs [tail lines]

Notes:
  - Intended for macOS single-machine deployment/development.
  - Canonical service label is chimera-iceclaw; the binary remains ironclaw.
  - The process is managed through launchctl for stable background execution.
  - Logs are written to ~/.ironclaw/logs/ by default.
  - PID file is stored at ~/.ironclaw/run/ironclaw.pid for compatibility.
  - `--binary` is useful for immutable release snapshots and rollback.
EOF
}

ensure_dirs() {
  deploy_prepare_runtime_dirs
}

pid_value() {
  if [ -f "${PID_FILE}" ]; then
    tr -d '[:space:]' < "${PID_FILE}"
  fi
}

is_ironclaw_process() {
  local pid="$1"
  local cmdline
  cmdline="$(ps -p "${pid}" -o command= 2>/dev/null || true)"
  [[ "${cmdline}" =~ /ironclaw(-[0-9]{8}-[0-9]{6}-[0-9a-f]+)?([[:space:]]run)?$ ]]
}

discover_pid() {
  local pid

  pid="$(pid_value)"
  if [ -n "${pid}" ] && kill -0 "${pid}" 2>/dev/null && is_ironclaw_process "${pid}"; then
    printf '%s\n' "${pid}"
    return 0
  fi

  pid="$(
    ps -axo pid=,command= | awk '
      /\/ironclaw(-[0-9]{8}-[0-9]{6}-[0-9a-f]+)?( run)?$/ && $0 !~ /macos-service\.sh/ {
        print $1;
        exit
      }
    ' | tr -d '[:space:]'
  )"
  if [ -n "${pid}" ] && kill -0 "${pid}" 2>/dev/null && is_ironclaw_process "${pid}"; then
    printf '%s\n' "${pid}"
    return 0
  fi

  return 1
}

is_running() {
  discover_pid >/dev/null 2>&1
}

xml_escape() {
  printf '%s' "$1" | sed \
    -e 's/&/\&amp;/g' \
    -e 's/</\&lt;/g' \
    -e 's/>/\&gt;/g'
}

write_launch_agent_plist() {
  local selected_binary_path="$1"
  local log_file="$2"

  mkdir -p "${LAUNCH_AGENT_DIR}"
  cat > "${PLIST_PATH}" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$(xml_escape "${LAUNCHCTL_LABEL}")</string>
  <key>ProgramArguments</key>
  <array>
    <string>$(xml_escape "${selected_binary_path}")</string>
    <string>run</string>
  </array>
  <key>WorkingDirectory</key>
  <string>$(xml_escape "${REPO_ROOT}")</string>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>EnvironmentVariables</key>
  <dict>
    <key>CLI_ENABLED</key>
    <string>false</string>
    <key>RUST_LOG</key>
    <string>$(xml_escape "${DEFAULT_RUST_LOG}")</string>
    <key>HOME</key>
    <string>$(xml_escape "${HOME}")</string>
    <key>PATH</key>
    <string>/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
  <key>StandardOutPath</key>
  <string>$(xml_escape "${log_file}")</string>
  <key>StandardErrorPath</key>
  <string>$(xml_escape "${log_file}")</string>
</dict>
</plist>
EOF
}

launchctl_bootout() {
  /bin/launchctl bootout "${LAUNCHCTL_DOMAIN}" "${PLIST_PATH}" >/dev/null 2>&1 \
    || /bin/launchctl unload -w "${PLIST_PATH}" >/dev/null 2>&1 \
    || true
}

launchctl_bootstrap() {
  /bin/launchctl bootstrap "${LAUNCHCTL_DOMAIN}" "${PLIST_PATH}" >/dev/null 2>&1 \
    || /bin/launchctl load -w "${PLIST_PATH}" >/dev/null 2>&1
  /bin/launchctl kickstart -k "${LAUNCHCTL_DOMAIN}/${LAUNCHCTL_LABEL}" >/dev/null 2>&1 || true
}

launchctl_service_loaded() {
  /bin/launchctl print "${LAUNCHCTL_DOMAIN}/${LAUNCHCTL_LABEL}" >/dev/null 2>&1
}

build_binary() {
  local target_dir
  target_dir="$(deploy_resolve_target_dir)"
  echo "==> Building ${SERVICE_LABEL} (binary: ${LEGACY_LABEL})"
  (
    cd "${REPO_ROOT}"
    CARGO_TARGET_DIR="${target_dir}" cargo build
  )
}

wait_for_service_ready() {
  local elapsed=0
  local gateway_enabled gateway_base_url gateway_port gateway_token probe_host
  gateway_enabled="$(deploy_gateway_enabled)"
  gateway_base_url="$(deploy_gateway_base_url)"
  gateway_port="$(deploy_gateway_port)"
  gateway_token="$(deploy_gateway_token)"
  probe_host="$(deploy_gateway_probe_host)"

  while [ "${elapsed}" -lt "${STARTUP_TIMEOUT_SECS}" ]; do
    local pid
    pid="$(discover_pid 2>/dev/null || true)"
    if [ -n "${pid}" ] && kill -0 "${pid}" 2>/dev/null; then
      printf '%s\n' "${pid}" > "${PID_FILE}"
    elif ! launchctl_service_loaded; then
      return 1
    fi

    if [ -e "${CURRENT_LOG}" ] && \
      grep -q "Another IronClaw instance is already running" "${CURRENT_LOG}" 2>/dev/null; then
      return 1
    fi

    if [ "${gateway_enabled}" = "true" ]; then
      if curl -fsS --max-time 2 \
        -H "Authorization: Bearer ${gateway_token}" \
        "${gateway_base_url}/api/gateway/status" >/dev/null 2>&1; then
        return 0
      fi
      if [ -n "${pid}" ] && \
        lsof -a -p "${pid}" -nP -iTCP:"${gateway_port}" -sTCP:LISTEN >/dev/null 2>&1; then
        return 0
      fi
    else
      if [ -n "${pid}" ] && \
        lsof -a -p "${pid}" -nP -iTCP -sTCP:LISTEN >/dev/null 2>&1; then
        return 0
      fi
    fi

    sleep "${STARTUP_POLL_INTERVAL_SECS}"
    elapsed=$((elapsed + STARTUP_POLL_INTERVAL_SECS))
  done

  if [ "${gateway_enabled}" = "true" ]; then
    lsof -nP -iTCP -sTCP:LISTEN | grep -q "${probe_host}:${gateway_port}" && return 0
  fi
  return 1
}

start_service() {
  local build_requested="${1:-false}"
  local selected_binary_path="${2:-$(deploy_default_binary_path)}"
  ensure_dirs

  if is_running; then
    local existing_pid
    existing_pid="$(discover_pid)"
    printf '%s\n' "${existing_pid}" > "${PID_FILE}"
    deploy_record_binary_path "${selected_binary_path}"
    echo "${SERVICE_LABEL} is already running (pid ${existing_pid})"
    echo "log: ${CURRENT_LOG}"
    return 0
  fi

  if [ "${selected_binary_path}" = "$(deploy_default_binary_path)" ] && \
    { [ "${build_requested}" = "true" ] || [ ! -x "${selected_binary_path}" ]; }; then
    build_binary
  fi

  if [ ! -x "${selected_binary_path}" ]; then
    echo "ERROR: binary not found at ${selected_binary_path}"
    exit 1
  fi

  local ts log_file
  ts="$(date '+%Y%m%d-%H%M%S')"
  log_file="${LOG_DIR}/ironclaw-${ts}.log"
  : > "${log_file}"
  ln -sfn "${log_file}" "${CURRENT_LOG}"

  echo "==> Starting ${SERVICE_LABEL}"
  echo "repo: ${REPO_ROOT}"
  echo "binary: ${selected_binary_path}"
  echo "log: ${log_file}"

  write_launch_agent_plist "${selected_binary_path}" "${log_file}"
  launchctl_bootout
  launchctl_bootstrap
  deploy_record_binary_path "${selected_binary_path}"

  sleep 1
  if wait_for_service_ready; then
    local actual_pid
    actual_pid="$(discover_pid 2>/dev/null || true)"
    if [ -n "${actual_pid}" ]; then
      printf '%s\n' "${actual_pid}" > "${PID_FILE}"
      echo "${SERVICE_LABEL} started (pid ${actual_pid})"
    else
      echo "${SERVICE_LABEL} started"
    fi
    echo "tail logs with: bash deploy/macos-service.sh logs"
  else
    echo "ERROR: ${SERVICE_LABEL} failed to start"
    echo "check log: ${log_file}"
    exit 1
  fi
}

stop_service() {
  ensure_dirs
  local pid
  pid="$(discover_pid 2>/dev/null || true)"
  if [ -n "${pid}" ]; then
    echo "==> Stopping ${SERVICE_LABEL} (pid ${pid})"
  else
    echo "==> Stopping ${SERVICE_LABEL}"
  fi

  launchctl_bootout

  if [ -n "${pid}" ]; then
    kill "${pid}" 2>/dev/null || true
  fi

  local waited=0
  while [ -n "${pid}" ] && kill -0 "${pid}" 2>/dev/null; do
    if [ "${waited}" -ge 20 ]; then
      echo "==> Escalating to SIGKILL"
      kill -9 "${pid}" 2>/dev/null || true
      break
    fi
    sleep 1
    waited=$((waited + 1))
  done

  rm -f "${PID_FILE}"
  echo "${SERVICE_LABEL} stopped"
}

status_service() {
  ensure_dirs
  local binary_path
  binary_path="$(deploy_current_binary_path)"
  local pid
  pid="$(discover_pid 2>/dev/null || true)"
  if [ -n "${pid}" ]; then
    printf '%s\n' "${pid}" > "${PID_FILE}"
    echo "status: running"
    echo "pid: ${pid}"
    echo "binary: ${binary_path}"
    echo "plist: ${PLIST_PATH}"
    echo "log: ${CURRENT_LOG}"
    tail -n 20 "${CURRENT_LOG}" 2>/dev/null || true
  elif launchctl_service_loaded; then
    echo "status: loaded"
    echo "binary: ${binary_path}"
    echo "plist: ${PLIST_PATH}"
    echo "log: ${CURRENT_LOG}"
  else
    echo "status: stopped"
    echo "binary: ${binary_path}"
    echo "plist: ${PLIST_PATH}"
    echo "log: ${CURRENT_LOG}"
  fi
}

logs_service() {
  ensure_dirs
  local mode="${1:-follow}"
  if [ ! -e "${CURRENT_LOG}" ]; then
    echo "No log file at ${CURRENT_LOG}"
    exit 1
  fi

  if [ "${mode}" = "follow" ]; then
    tail -f "${CURRENT_LOG}"
  else
    tail -n "${mode}" "${CURRENT_LOG}"
  fi
}

cmd="${1:-}"
build_requested="false"
explicit_binary_path=""

case "${cmd}" in
  start)
    shift
    while [ $# -gt 0 ]; do
      case "$1" in
        --build)
          build_requested="true"
          shift
          ;;
        --binary)
          explicit_binary_path="${2:-}"
          if [ -z "${explicit_binary_path}" ]; then
            echo "ERROR: --binary requires a value"
            exit 1
          fi
          shift 2
          ;;
        *)
          usage
          exit 1
          ;;
      esac
    done
    start_service "${build_requested}" "${explicit_binary_path:-$(deploy_default_binary_path)}"
    ;;
  stop)
    stop_service
    ;;
  restart)
    shift
    while [ $# -gt 0 ]; do
      case "$1" in
        --build)
          build_requested="true"
          shift
          ;;
        --binary)
          explicit_binary_path="${2:-}"
          if [ -z "${explicit_binary_path}" ]; then
            echo "ERROR: --binary requires a value"
            exit 1
          fi
          shift 2
          ;;
        *)
          usage
          exit 1
          ;;
      esac
    done
    stop_service
    start_service "${build_requested}" "${explicit_binary_path:-$(deploy_default_binary_path)}"
    ;;
  status)
    status_service
    ;;
  logs)
    shift || true
    logs_service "${1:-follow}"
    ;;
  *)
    usage
    exit 1
    ;;
esac
