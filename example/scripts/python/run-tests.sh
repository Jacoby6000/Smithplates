#!/usr/bin/env bash
# Run pytest and shared HTTP reference tests for example/python.
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

export PYTHONUNBUFFERED=1

ensure_example_env

for module in tests/test_codegen_sync.py tests/test_api.py tests/test_websocket.py; do
  echo "==> example/python pytest $module"
  uv run pytest "$module"
done

for backend in sqlite postgres; do
  echo "==> example/python pytest ($backend integration)"
  uv run pytest "tests/petstore/db/$backend" -m "integration and $backend"
done

echo "==> example/python shared HTTP reference tests (Smithplates client)"
"${REPO_ROOT}/example/tests/run-tests.sh" python python

echo "==> example/openapi-reference-python shared HTTP reference tests"
"${REPO_ROOT}/example/tests/run-tests.sh" openapi-reference-python python
