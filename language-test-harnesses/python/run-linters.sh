#!/usr/bin/env bash
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

ensure_uv_env
config="$HARNESS_DIR/pyproject.toml"
declare -A ruff_files=()

collect_sql_files() {
  local case_dir=$1 impl=$2 root=$3 test_dir=$4 dir
  for dir in "$root/models" "$root/$impl"; do
    [[ -d $dir ]] || continue
    find "$dir" -name '*.py' -type f || return "$?"
  done
  find "$root" -maxdepth 1 -name '*.py' -type f || return "$?"
  find "$test_dir" "$case_dir/" -maxdepth 1 -name 'test_*.py' -type f
}

lint_case() {
  local case_dir=$1 impl=${2:-http} files path
  local label="${case_dir##*/} / $impl"
  local -a python_files mypy_files=()
  if [[ $impl == http ]]; then
    files=$(find "$case_dir/expected/src" -name '*.py' -type f) || return "$?"
  else
    files=$(collect_sql_files "$@") || return "$?"
  fi
  if [[ -z $files ]]; then
    echo "no Python files to lint for ${label}" >&2
    return 1
  fi

  mapfile -t python_files <<< "$files" || return 1
  if [[ $impl == http ]]; then
    python_files+=("$case_dir"/test_*.py)
    while IFS= read -r path || [[ -n $path ]]; do
      [[ $path =~ [^[:space:]] ]] || continue
      mypy_files+=("$case_dir/$path")
    done < "$case_dir/mypy-files.txt" || return 1
    if (( ${#mypy_files[@]} == 0 )); then
      echo "no mypy files for $label" >&2
      return 1
    fi
  else
    mypy_files=("${python_files[@]}")
  fi

  for path in "${python_files[@]}"; do
    ruff_files["$path"]=1
  done
  echo "==> ${label} mypy"
  uv run mypy --strict --explicit-package-bases --config-file "$config" "${mypy_files[@]}"
}

foreach_python_variant lint_case
foreach_python_http_case lint_case

echo "==> Python fixtures ruff check"
uv run ruff check --config "$config" "${!ruff_files[@]}"
echo "==> Python fixtures ruff format --check"
uv run ruff format --check --config "$config" "${!ruff_files[@]}"
