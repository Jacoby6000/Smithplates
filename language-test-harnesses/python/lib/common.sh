#!/usr/bin/env bash
# Shared helpers for Python language-test-harness scripts.
# shellcheck shell=bash

HARNESS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "${HARNESS_DIR}/../.." && pwd)"
TESTS_ROOT="${REPO_ROOT}/templates/python/tests"
shopt -s nullglob

ensure_uv_env() {
  cd "${HARNESS_DIR}" || return 1
  uv sync
}

configure_case_env() {
  local src_root=$1 stubs
  shift
  export PYTHONPATH="$src_root" MYPYPATH="$src_root" PYTHONDONTWRITEBYTECODE=1
  for stubs in "$@"; do
    if [[ -d $stubs ]]; then
      MYPYPATH="$stubs:$MYPYPATH"
    fi
  done
}

has_derived_sql_tests() {
  local test_file
  for test_file in "$1"/test_*_derived_sql.py; do
    [[ -e $test_file ]] && return 0
  done
  return 1
}

foreach_python_variant() {
  local callback=$1 service=${SMITHYSTACHE_PYTHON_SERVICE_TYPE:-all}
  local impl_filter=${SMITHYSTACHE_PYTHON_IMPL:-all}
  local -a impls
  case "$impl_filter" in
    all) impls=(sqlite postgres) ;;
    sqlite|postgres) impls=("$impl_filter") ;;
    *)
      echo "error: unknown Python impl filter: $impl_filter" >&2
      return 2
      ;;
  esac

  local case_dir namespace_root namespace impl test_dir status
  local found_namespace=0 failures=0
  local -A matched=()
  for case_dir in "$TESTS_ROOT"/*; do
    for namespace_root in "$case_dir"/expected/src/generated/*; do
      [[ -d $namespace_root ]] || continue
      found_namespace=1
      namespace=${namespace_root##*/}
      case "$service" in
        all) ;;
        db) [[ ${case_dir##*/} == sql-* ]] || continue ;;
        *) [[ $namespace == "$service" ]] || continue ;;
      esac

      for impl in "${impls[@]}"; do
        [[ ! -f "$namespace_root/$impl/unsupported.md" ]] || continue
        test_dir="$case_dir/expected/test/$namespace/$impl"
        has_derived_sql_tests "$test_dir" || continue

        matched[$impl]=1
        configure_case_env "$case_dir/expected/src" "$test_dir/stubs" "$test_dir/../../../../stubs"
        if "$callback" "$case_dir" "$impl" "$namespace_root" "$test_dir"; then
          continue
        else
          status=$?
          # Bash reports a child interrupted by INT or TERM as 128 + signal.
          [[ $status != 130 && $status != 143 ]] || return "$status"
          failures=$((failures + 1))
        fi
      done
    done
  done

  if (( ! found_namespace )) && [[ $service == all || $service == db ]]; then
    echo "error: no Python namespaces discovered under $TESTS_ROOT/*/expected/src/generated" >&2
    return 1
  fi
  for impl in "${impls[@]}"; do
    if [[ -z ${matched[$impl]:-} ]]; then
      echo "error: no Python SQL variants for $impl (service: $service)" >&2
      return 1
    fi
  done

  if (( failures )); then
    echo "${failures} case variant(s) failed" >&2
    return 1
  fi
}

foreach_python_http_case() {
  local callback=$1 case_dir status failures=0 found=0

  if [[ "${SMITHYSTACHE_PYTHON_SERVICE_TYPE:-all}" == "db" ]]; then
    return 0
  fi

  for case_dir in "$TESTS_ROOT"/http-*; do
    [[ -f "$case_dir/mypy-files.txt" ]] || continue
    found=1
    configure_case_env "$case_dir/expected/src"
    if "$callback" "$case_dir"; then
      continue
    else
      status=$?
      [[ $status != 130 && $status != 143 ]] || return "$status"
      failures=$((failures + 1))
    fi
  done

  if (( ! found )); then
    echo "error: no Python HTTP cases found under ${TESTS_ROOT}/http-*/mypy-files.txt" >&2
    return 1
  fi

  if (( failures )); then
    echo "${failures} HTTP case(s) failed" >&2
    return 1
  fi
}
