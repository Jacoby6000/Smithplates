#!/usr/bin/env bash
# Run @pytest.mark.integration suites from templates/python/tests golden expected/ trees.
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

export PYTHONUNBUFFERED=1

scratch="${REPO_ROOT}/target/language-test-harnesses/python"
mkdir -p "$scratch"
# Pytest empties --basetemp before use, including in concurrent focused runs.
basetemp=$(mktemp -d "$scratch/pytest.XXXXXXXX")
trap 'rm -rf "$basetemp"' EXIT
ensure_uv_env

common_args=(
  -c "$HARNESS_DIR/pyproject.toml"
  --basetemp="${basetemp}"
  -p no:cacheprovider
)

if [[ $# -gt 0 ]]; then
  uv run pytest "${common_args[@]}" "$@"
  exit
fi

run_variant_tests() {
  local case_dir=$1 impl=$2 test_dir=$4 files
  local -a runtime_tests=()
  echo "==> pytest ${case_dir##*/} / $impl"
  files=$(find "$case_dir/" -maxdepth 1 -name 'test_*.py' -type f) || return "$?"
  if [[ -n $files ]]; then
    mapfile -t runtime_tests <<< "$files" || return 1
  fi
  uv run pytest "${common_args[@]}" -m "integration and ${impl}" "${test_dir}" "${runtime_tests[@]}"
}

run_http_case_tests() {
  local case_dir=$1
  local -a tests=("$case_dir"/test_*.py)
  if [[ ${#tests[@]} -eq 0 ]]; then
    echo "error: no Python HTTP tests for ${case_dir##*/}" >&2
    return 1
  fi

  echo "==> pytest ${case_dir##*/} / http"
  uv run pytest "${common_args[@]}" --confcutdir="$case_dir/" "${tests[@]}"
}

foreach_python_variant run_variant_tests
foreach_python_http_case run_http_case_tests
