#!/usr/bin/env bash
set -euo pipefail

if (( $# == 0 )) || [[ ! -d "$1" ]]; then
  echo "Usage: $0 REPORT [java|python|typescript|rust|python-otel ...]" >&2
  exit 2
fi
report=$(realpath "$1")
shift
cd "$(dirname "$0")/../.."
jobs=${SMITHPLATES_HARNESS_JOBS-2}
if [[ $jobs != 1 && $jobs != 2 ]]; then
  echo "SMITHPLATES_HARNESS_JOBS must be 1 or 2" >&2
  exit 2
fi
(( $# )) || set -- java python typescript rust python-otel
declare -A selected=()
for language in "$@"; do
  case $language in
    java|python|typescript|rust|python-otel) ;;
    *) echo "Unknown harness: $language" >&2; exit 2 ;;
  esac
  if [[ -n ${selected[$language]:-} ]]; then
    echo "Duplicate harness: $language" >&2
    exit 2
  fi
  selected[$language]=1
done

mkdir -p rust/target/rust-parity
echo "Report: $report"
export UV_LOCKED=1 PYTHONDONTWRITEBYTECODE=1 SMITHY_ROOT_DIR="$PWD"
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source scripts/lib/resolve-smithy-build-versions.sh "$PWD"
[[ $SMITHPLATES_BIN == /* ]] || SMITHPLATES_BIN=$(command -v "$SMITHPLATES_BIN")
unset UV_PROJECT_ENVIRONMENT PYTHONPATH MYPYPATH VIRTUAL_ENV
unset MYPY_CACHE_DIR RUFF_CACHE_DIR PYTEST_ADDOPTS PYTEST_DEBUG_TEMPROOT
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
unset SMITHYSTACHE_PYTHON_IMPL SMITHYSTACHE_PYTHON_SERVICE_TYPE SMITHPLATES_TEST_POSTGRES_DSN
exec python3 scripts/parity/harnesses.py "$report" "$jobs" "$@"
