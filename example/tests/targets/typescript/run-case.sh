#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: run-case.sh <case-file> <server-context-file>" >&2
  exit 1
fi

target=${0%/*}
[[ $0 == */* ]] || target=.
project="$target/../../../typescript"
exec "$project/node_modules/.bin/tsx" --tsconfig "$project/tsconfig.json" "$target/run_case.ts" "$@"
