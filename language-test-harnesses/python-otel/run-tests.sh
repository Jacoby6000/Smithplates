#!/usr/bin/env bash
set -euo pipefail

case "${SMITHYSTACHE_VALIDATE_TARGET:-all}" in
  all|python) ;;
  *) exit 0 ;;
esac

cd "$(dirname "$0")"
build=../../scripts/build-python-otel.sh
export SMITHPLATES_OTEL_VARIANT=default
"$build"
PYTHONPATH=target/build/smithy/source/smithplates/src \
  uv run --locked --isolated python tests/api_only.py
uv run --locked --extra tests pytest
for variant in httpx2 metrics traces; do
  export SMITHPLATES_OTEL_VARIANT="$variant"
  "$build" --reuse
  tests=(tests/test_integration.py)
  if [[ "$variant" == httpx2 ]]; then
    tests+=(tests/test_client_traces.py)
  fi
  uv run --locked --extra tests pytest "${tests[@]}"
done
