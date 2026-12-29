#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: start-server.sh <context-file> <pid-file>" >&2
  exit 1
fi

target=${0%/*}
[[ $0 == */* ]] || target=.
exec uv run --project "$target/../../../python" python "$target/start_server.py" "$@"
