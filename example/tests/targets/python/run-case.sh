#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: run-case.sh <case-file> <server-context-file>" >&2
  exit 1
fi

target=${0%/*}
[[ $0 == */* ]] || target=.
project="$target/../../../python"
export PYTHONPATH="$project/src:$target/../../lib${PYTHONPATH:+:$PYTHONPATH}"
exec uv run --project "$project" python "$target/run_case.py" "$@"
