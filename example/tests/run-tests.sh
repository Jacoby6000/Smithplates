#!/usr/bin/env bash
set -euo pipefail

TESTS_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=example/tests/lib/colors.sh
source "${TESTS_ROOT}/lib/colors.sh"
# shellcheck source=example/tests/lib/targets.sh
source "${TESTS_ROOT}/lib/targets.sh"

if [[ $# -lt 2 ]]; then
  echo "Usage: ${0##*/} <client-language-target> <server-language-target> [test-case-name ...]" >&2
  echo "Example: ${0##*/} python python health-check pet-crud-lifecycle" >&2
  exit 2
fi

CLIENT_TARGET="$1"
SERVER_TARGET="$2"
shift 2

START_SERVER=$(resolve_target "$SERVER_TARGET" server start-server.sh)
RUN_CASE=$(resolve_target "$CLIENT_TARGET" client run-case.sh)

mapfile -t CASE_NAMES < <(filter_case_names "$@")
if (( ${#CASE_NAMES[@]} == 0 )); then
  if (( $# )); then
    print_fail "no test cases matched: $*"
  else
    print_fail "no test cases found under ${TESTS_ROOT}/cases"
  fi
  exit 1
fi

RUN_DIR="$(mktemp -d "${TMPDIR:-/tmp}/smithystache-example-tests.XXXXXX")"
CONTEXT_FILE="${RUN_DIR}/server-context.json"
PID_FILE="${RUN_DIR}/server.pid"

cleanup() {
  local pid
  if [[ -f $PID_FILE ]]; then
    pid=$(<"$PID_FILE")
    if [[ $pid =~ ^[1-9][0-9]*$ ]]; then
      kill "$pid" 2>/dev/null || true
    fi
  fi
  rm -rf "$RUN_DIR"
}
trap cleanup EXIT

print_info "Starting ${SERVER_TARGET} server for shared HTTP tests"
# Keep the server's temporary SQLite database under the same cleanup trap.
BASE_URL=$(TMPDIR="$RUN_DIR" "$START_SERVER" "$CONTEXT_FILE" "$PID_FILE")
print_info "Server ready at ${BASE_URL}"

passed=0
failed=0
for case_name in "${CASE_NAMES[@]}"; do
  print_info "Running ${case_name} (${CLIENT_TARGET} client -> ${SERVER_TARGET} server)"
  if "$RUN_CASE" "$TESTS_ROOT/cases/$case_name.case.json" "$CONTEXT_FILE"; then
    print_pass "${case_name}"
    ((++passed))
  else
    print_fail "${case_name}"
    ((++failed))
  fi
done

print_summary "$passed" "$failed" 0
(( failed == 0 ))
