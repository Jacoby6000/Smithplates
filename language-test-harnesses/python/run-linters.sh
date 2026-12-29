#!/usr/bin/env bash
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

ensure_uv_env

run_linters() {
  local label=$1 files=$2 http_dir=${3:-} path
  local config="$HARNESS_DIR/pyproject.toml"
  local -a python_files mypy_files=()
  if [[ -z $files ]]; then
    echo "no Python files to lint for ${label}" >&2
    return 1
  fi

  mapfile -t python_files <<< "$files" || return 1
  if [[ -n $http_dir ]]; then
    python_files+=("$http_dir"/test_*.py)
    while IFS= read -r path || [[ -n $path ]]; do
      if [[ $path =~ [^[:space:]] ]]; then
        mypy_files+=("$http_dir/$path")
      fi
    done < "$http_dir/mypy-files.txt" || return 1
    if (( ${#mypy_files[@]} == 0 )); then
      echo "no mypy files for $label" >&2
      return 1
    fi
  else
    mypy_files=("${python_files[@]}")
  fi

  echo "==> ${label} ruff check"
  uv run ruff check --config "$config" "${python_files[@]}" || return 1
  echo "==> ${label} ruff format --check"
  uv run ruff format --check --config "$config" "${python_files[@]}" || return 1
  echo "==> ${label} mypy"
  uv run mypy --strict --explicit-package-bases --config-file "$config" "${mypy_files[@]}" || return 1
}

collect_sql_files() {
  local case_dir=$1 impl=$2 root=$3 test_dir=$4 dir
  for dir in "$root/models" "$root/$impl"; do
    if [[ -d $dir ]]; then
      find "$dir" -name '*.py' -type f || return 1
    fi
  done
  find "$root" -maxdepth 1 -name '*.py' -type f || return 1
  find "$test_dir" "$case_dir/" -maxdepth 1 -name 'test_*.py' -type f
}

run_variant_linters() {
  local case_dir=$1 impl=$2 files
  files=$(collect_sql_files "$@") || return 1
  run_linters "${case_dir##*/} / $impl" "$files"
}

run_http_case_linters() {
  local case_dir=$1 files
  files=$(find "$case_dir/expected/src" -name '*.py' -type f) || return 1
  run_linters "${case_dir##*/} / http" "$files" "$case_dir"
}

foreach_python_variant run_variant_linters
foreach_python_http_case run_http_case_linters
