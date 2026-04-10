#!/usr/bin/env bash

deploy_script_dir() {
  cd "$(dirname "${BASH_SOURCE[0]}")" && pwd
}

deploy_repo_root() {
  cd "$(deploy_script_dir)/.." && pwd
}

deploy_base_dir() {
  printf '%s\n' "${CHIMERA_ICECLAW_BASE_DIR:-${IRONCLAW_BASE_DIR:-${HOME}/.ironclaw}}"
}

deploy_run_dir() {
  printf '%s/run\n' "$(deploy_base_dir)"
}

deploy_log_dir() {
  printf '%s/logs\n' "$(deploy_base_dir)"
}

deploy_releases_dir() {
  printf '%s/releases\n' "$(deploy_base_dir)"
}

deploy_env_file() {
  printf '%s/.env\n' "$(deploy_base_dir)"
}

deploy_pid_file() {
  printf '%s/ironclaw.pid\n' "$(deploy_run_dir)"
}

deploy_current_log() {
  printf '%s/ironclaw.current.log\n' "$(deploy_log_dir)"
}

deploy_binary_path_file() {
  printf '%s/ironclaw.binary_path\n' "$(deploy_run_dir)"
}

deploy_resolve_target_dir() {
  if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    printf '%s\n' "${CARGO_TARGET_DIR}"
    return
  fi

  local repo_root configured
  repo_root="$(deploy_repo_root)"
  if [ -f "${repo_root}/.cargo/config.toml" ]; then
    configured="$(
      sed -nE 's/^[[:space:]]*target-dir[[:space:]]*=[[:space:]]*"([^"]+)"[[:space:]]*$/\1/p' \
        "${repo_root}/.cargo/config.toml" | head -n 1
    )"
    if [ -n "${configured}" ]; then
      printf '%s\n' "${configured}"
      return
    fi
  fi

  printf '%s/target\n' "${repo_root}"
}

deploy_default_binary_path() {
  printf '%s/debug/ironclaw\n' "$(deploy_resolve_target_dir)"
}

deploy_read_env_file_value() {
  local key="$1"
  local default_value="${2:-}"
  local env_file value
  env_file="$(deploy_env_file)"
  if [ ! -f "${env_file}" ]; then
    printf '%s\n' "${default_value}"
    return
  fi

  value="$(
    sed -nE "s/^[[:space:]]*${key}[[:space:]]*=[[:space:]]*\"?([^\"]*)\"?[[:space:]]*$/\\1/p" \
      "${env_file}" | tail -n 1
  )"
  if [ -n "${value}" ]; then
    printf '%s\n' "${value}"
  else
    printf '%s\n' "${default_value}"
  fi
}

deploy_config_value() {
  local key="$1"
  local default_value="${2:-}"
  if [ -n "${!key:-}" ]; then
    printf '%s\n' "${!key}"
    return
  fi
  deploy_read_env_file_value "${key}" "${default_value}"
}

deploy_gateway_enabled() {
  local value
  value="$(deploy_config_value "GATEWAY_ENABLED" "true")"
  case "${value}" in
    true|TRUE|1|yes|YES) printf 'true\n' ;;
    *) printf 'false\n' ;;
  esac
}

deploy_gateway_host() {
  deploy_config_value "GATEWAY_HOST" "127.0.0.1"
}

deploy_gateway_port() {
  deploy_config_value "GATEWAY_PORT" "3000"
}

deploy_gateway_token() {
  deploy_config_value "GATEWAY_AUTH_TOKEN" "dev-token"
}

deploy_gateway_probe_host() {
  local host
  host="$(deploy_gateway_host)"
  case "${host}" in
    0.0.0.0|::) printf '127.0.0.1\n' ;;
    *) printf '%s\n' "${host}" ;;
  esac
}

deploy_gateway_base_url() {
  printf 'http://%s:%s\n' "$(deploy_gateway_probe_host)" "$(deploy_gateway_port)"
}

deploy_current_binary_path() {
  local binary_path_file
  binary_path_file="$(deploy_binary_path_file)"
  if [ -f "${binary_path_file}" ]; then
    tr -d '[:space:]' < "${binary_path_file}"
    return
  fi
  deploy_default_binary_path
}

deploy_record_binary_path() {
  local binary_path="$1"
  mkdir -p "$(deploy_run_dir)"
  printf '%s\n' "${binary_path}" > "$(deploy_binary_path_file)"
}

deploy_prepare_runtime_dirs() {
  mkdir -p "$(deploy_run_dir)" "$(deploy_log_dir)" "$(deploy_releases_dir)"
}
