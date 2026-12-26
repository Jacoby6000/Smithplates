# shellcheck shell=bash

smithystache_validate_target_usage() {
  cat <<'EOF' >&2
Targets (--target):
  all                 generator, templates and examples (default)
  plugin, generator   Rust workspace only
  templates           all language fixtures and harnesses
  python              Python fixtures and harnesses, including telemetry tests
  python/db           Python SQL fixtures and both database harnesses
  python/db/sqlite    SQL fixtures and SQLite harness
  python/db/postgres  SQL fixtures and PostgreSQL harness
  typescript          TypeScript client fixtures and harness
  rust                Rust client fixtures and harness
  examples            all example projects
  examples/python     Python example
  examples/typescript TypeScript example
EOF
}

smithystache_validate_normalize_target() {
  local target="${1:-all}"
  case "${target,,}" in
    generator) echo plugin ;;
    all|plugin|templates|python|python/db|python/db/sqlite|python/db/postgres|typescript|rust|examples|examples/python|examples/typescript)
      echo "${target,,}"
      ;;
    *)
      echo "error: unknown validate target: $target" >&2
      smithystache_validate_target_usage
      return 2
      ;;
  esac
}

smithystache_validate_target_needs_postgres_docker() {
  case "$1" in
    all|templates|python|python/db|python/db/postgres|examples|examples/python) return 0 ;;
    *) return 1 ;;
  esac
}

smithystache_validate_apply_python_target_env() {
  unset SMITHYSTACHE_PYTHON_SERVICE_TYPE SMITHYSTACHE_PYTHON_IMPL
  case "$1" in
    python/db|python/db/*) export SMITHYSTACHE_PYTHON_SERVICE_TYPE=db ;;
  esac
  case "$1" in
    python/db/sqlite|python/db/postgres) export SMITHYSTACHE_PYTHON_IMPL="${1##*/}" ;;
  esac
}
