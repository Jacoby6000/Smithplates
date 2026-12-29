#!/usr/bin/env bash
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

ensure_example_env

python_files=()
format_files=()
for dir in src/server src/generated/petstore tests; do
  [[ -d $dir ]] || continue
  files=$(find "$dir" -name '*.py' -type f ! -path '*/stubs/*')
  [[ -n $files ]] || continue
  mapfile -t paths <<< "$files"
  python_files+=("${paths[@]}")
  if [[ $dir != src/generated/petstore ]]; then
    format_files+=("${paths[@]}")
  fi
done
if (( ${#format_files[@]} == 0 )); then
  echo "error: no Python files found under ${EXAMPLE_ROOT}/src/server or tests" >&2
  exit 1
fi

echo "==> example/python ruff check"
uv run --group dev ruff check --config pyproject.toml "${python_files[@]}"

echo "==> example/python ruff format --check (hand-written)"
uv run --group dev ruff format --check --config pyproject.toml "${format_files[@]}"

for target in src/server tests/test_api.py tests/test_websocket.py tests/petstore/db/sqlite; do
  [[ -e $target ]] || continue
  echo "==> example/python mypy $target"
  uv run --group dev mypy --explicit-package-bases "$target"
done

shopt -s nullglob
postgres_tests=(tests/petstore/db/postgres/test_*.py)
if (( ${#postgres_tests[@]} )); then
  echo "==> example/python mypy tests/petstore/db/postgres (derived SQL)"
  uv run --group dev mypy --explicit-package-bases "${postgres_tests[@]}"
fi
