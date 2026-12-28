#!/usr/bin/env bash
# Run Rust workspace tests and/or language suites.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=scripts/lib/validate-target.sh
source scripts/lib/validate-target.sh

test_generator() (
  cd rust
  cargo test --workspace --locked
)

test_templates() (
  local target=$1 log report
  local -a harnesses
  case "$target" in
    all|templates) harnesses=(java python typescript rust python-otel) ;;
    python) harnesses=(python python-otel) ;;
    typescript|rust) harnesses=("$target") ;;
    python/db|python/db/sqlite|python/db/postgres)
      # The isolated runner clears filters and requires a complete language report.
      # Check all SQL goldens before running the requested dialect on those files.
      SMITHYSTACHE_VALIDATE_TARGET="$target" ./scripts/run-template-golden-tests.sh
      smithystache_validate_apply_python_target_env "$target"
      ./language-test-harnesses/python/run-tests.sh
      return
      ;;
    *) echo "error: invalid template target: $target" >&2; exit 2 ;;
  esac

  mkdir -p rust/target
  log=$(mktemp rust/target/validate.XXXXXXXX)
  trap 'rm -f "$log"' EXIT
  SMITHYSTACHE_VALIDATE_TARGET="$target" ./scripts/run-template-golden-tests.sh | tee "$log"
  report=$(sed -n 's/^Report: //p' "$log")
  if [[ ! -d $report ]]; then
    echo "error: missing comparison report" >&2
    exit 1
  fi
  SMITHPLATES_BIN="$PWD/rust/target/debug/smithplates" \
    ./scripts/rust-parity/run-harnesses.sh "$report" "${harnesses[@]}"
)

case "${1:-all}" in
  all) test_generator; test_templates all ;;
  plugin|generator) test_generator ;;
  templates) test_templates "${SMITHYSTACHE_VALIDATE_TARGET:-all}" ;;
  *) test_templates "$1" ;;
esac
