# shellcheck shell=bash
# Backend selection and validate actions for validate / validate.ps1.
# Requires ROOT (repository root) and set -euo pipefail in the caller.

# shellcheck source=scripts/lib/validate-target.sh
source "${ROOT}/scripts/lib/validate-target.sh"

smithystache_validate_usage() {
  cat <<'EOF' >&2
usage: ./validate [lint,test|build|lint|test] [--target TARGET]

Actions (comma-separated):
  build, lint   Cargo fmt and Clippy, language linters, example builds and lint
  test          Cargo tests, golden comparisons, language harnesses and example tests

Default: lint,test

Uses local tools. Override with SMITHYSTACHE_VALIDATE_BACKEND=local|nix|docker.
EOF
  smithystache_validate_target_usage
}

smithystache_validate_in_nix_shell() {
  [[ -n "${IN_NIX_SHELL:-}" ]]
}

smithystache_validate_actions_need_docker_socket() {
  local target="${SMITHYSTACHE_VALIDATE_TARGET:-all}"
  local action
  for action in "$@"; do
    if [[ "${action}" == "test" ]] && smithystache_validate_target_needs_postgres_docker "${target}"; then
      return 0
    fi
  done
  return 1
}

smithystache_validate_detect_backend() {
  local backend="${SMITHYSTACHE_VALIDATE_BACKEND:-local}"
  case "$backend" in
    local|nix|docker) echo "$backend" ;;
    *)
      echo "error: SMITHYSTACHE_VALIDATE_BACKEND must be local, nix or docker" >&2
      return 2
      ;;
  esac
}

smithystache_validate_run_actions_with_backend() {
  local backend="$1"
  shift

  case "${backend}" in
    local) ./scripts/run-validate-actions.sh "$@" ;;
    nix)
      if smithystache_validate_in_nix_shell; then
        ./scripts/run-validate-actions.sh "$@"
      else
        nix develop "${ROOT}" --accept-flake-config --command env \
          SMITHYSTACHE_VALIDATE_TARGET="${SMITHYSTACHE_VALIDATE_TARGET:-all}" \
          ./scripts/run-validate-actions.sh "$@"
      fi
      ;;
    docker)
      # shellcheck source=scripts/lib/docker-image.sh
      source "${ROOT}/scripts/lib/docker-image.sh"
      smithystache_ensure_docker_image
      local -a docker_env_args=(-e "SMITHYSTACHE_VALIDATE_TARGET=${SMITHYSTACHE_VALIDATE_TARGET:-all}")
      if smithystache_validate_actions_need_docker_socket "$@"; then
        docker_env_args+=(-v /var/run/docker.sock:/var/run/docker.sock)
      fi
      smithystache_docker_run "${docker_env_args[@]}" -- ./scripts/run-validate-actions.sh "$@"
      ;;
  esac
}

smithystache_validate_normalize_action() {
  local action
  action="$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')"
  case "${action}" in
    build|lint) echo lint ;;
    test) echo test ;;
    *)
      echo "error: unknown validate action: $1" >&2
      smithystache_validate_usage
      return 2
      ;;
  esac
}

smithystache_validate_parse_args() {
  local target="all" have_spec=0
  VALIDATE_ACTION_SPEC="lint,test"

  while [[ $# -gt 0 ]]; do
    case "$1" in
      -h|--help)
        smithystache_validate_usage 2>&1
        exit 0
        ;;
      --target)
        if [[ $# -lt 2 || -z "$2" ]]; then
          echo "error: --target requires a value" >&2
          smithystache_validate_usage
          return 2
        fi
        target="$2"
        shift 2
        ;;
      --target=?*)
        target="${1#--target=}"
        shift
        ;;
      -*)
        smithystache_validate_usage
        return 2
        ;;
      *)
        if (( have_spec )); then
          smithystache_validate_usage
          return 2
        fi
        VALIDATE_ACTION_SPEC="$1"
        have_spec=1
        shift
        ;;
    esac
  done

  target="$(smithystache_validate_normalize_target "${target}")" || return $?
  export SMITHYSTACHE_VALIDATE_TARGET="${target}"
}

smithystache_validate_main() {
  smithystache_validate_parse_args "$@" || return $?
  local spec="${VALIDATE_ACTION_SPEC}"

  local backend
  backend="$(smithystache_validate_detect_backend)" || return $?

  local target="${SMITHYSTACHE_VALIDATE_TARGET:-all}"
  echo "==> validate (${spec}, target=${target}) via ${backend}"

  local -a actions=() raw_parts
  local part normalized

  IFS=',' read -r -a raw_parts <<< "${spec// /}"
  for part in "${raw_parts[@]}"; do
    [[ -z "${part}" ]] && continue
    normalized="$(smithystache_validate_normalize_action "${part}")" || return $?
    if [[ " ${actions[*]} " != *" ${normalized} "* ]]; then
      actions+=("${normalized}")
    fi
  done

  if [[ ${#actions[@]} -eq 0 ]]; then
    smithystache_validate_usage
    return 2
  fi

  smithystache_validate_run_actions_with_backend "${backend}" "${actions[@]}"
}
