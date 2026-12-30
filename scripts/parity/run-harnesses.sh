#!/usr/bin/env bash
set -euo pipefail

if (( $# == 0 )) || [[ ! -d "$1" ]]; then
  echo "Usage: $0 REPORT [java|python|typescript|rust|python-otel ...]" >&2
  exit 2
fi
report=$(realpath "$1")
shift
cd "$(dirname "$0")/../.."
(( $# )) || set -- java python typescript rust python-otel
for language in "$@"; do
  case $language in
    java|python|typescript|rust|python-otel) ;;
    *) echo "Unknown harness: $language" >&2; exit 2 ;;
  esac
done

mkdir -p rust/target/rust-parity
work=$(mktemp -d "$PWD/rust/target/rust-parity/harness.XXXXXXXX")
echo "Harness: $work"
echo "Report: $report"
mkdir "$work/tmp" "$work/logs" "$work/scripts"
export UV_LOCKED=1 PYTHONDONTWRITEBYTECODE=1 SMITHY_ROOT_DIR="$PWD"
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source scripts/lib/resolve-smithy-build-versions.sh "$PWD"
[[ $SMITHPLATES_BIN == /* ]] || SMITHPLATES_BIN=$(command -v "$SMITHPLATES_BIN")
unset UV_PROJECT_ENVIRONMENT PYTHONPATH MYPYPATH VIRTUAL_ENV
unset SMITHYSTACHE_PYTHON_IMPL SMITHYSTACHE_PYTHON_SERVICE_TYPE SMITHPLATES_TEST_POSTGRES_DSN

# The Rust and TypeScript runners locate their fixtures via git rev-parse.
git init -q "$work"
git ls-files -z language-test-harnesses example/typescript/package.json scripts/lib/typescript.sh \
  'templates/python/tests/conftest.py' 'templates/python/tests/*/mypy-files.txt' \
  'templates/python/tests/*/test_*.py' 'templates/python/tests/*/stubs/*' \
  'templates/python/tests/*/fresh/test_*.py' \
  'templates/typescript/tests/*/tsconfig.json' 'templates/typescript/tests/*/*.test.ts' \
  ':!templates/*/tests/*/expected/**' |
  tar -cf - --null -T - | tar -xf - -C "$work"

failed=0
for language in "$@"; do
  echo "==> $language"
  if [[ $language == python-otel ]]; then
    stage=(cp scripts/parity/build-telemetry.sh "$work/scripts/build-python-otel.sh")
  else
    stage=(python3 scripts/parity/stage.py "$report" "$work" "$language" templates/"$language"/tests/*/smithy)
  fi
  "${stage[@]}" || { failed=1; continue; }
  for task in run-linters run-tests; do
    [[ $task != run-linters || ($language != python-otel && $language != java) ]] || continue
    log="$work/logs/$language-$task.log"
    if (
      cd "$work" || exit 1
      # tsx creates a Unix socket whose path must fit in sockaddr_un.
      if [[ $language != typescript ]]; then export TMPDIR="$work/tmp"; fi
      "./language-test-harnesses/$language/$task.sh"
    ) > "$log" 2>&1; then
      echo "PASS $language $task"
    else
      echo "FAIL $language $task: $log" >&2
      tail -n 15 "$log" >&2
      failed=1
    fi
  done
done
exit "$failed"
