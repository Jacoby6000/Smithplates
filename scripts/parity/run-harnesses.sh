#!/usr/bin/env bash
set -euo pipefail

if (( $# == 0 )) || [[ ! -d "$1" ]]; then
  echo "Usage: $0 REPORT [java|python|typescript|rust|python-otel ...]" >&2
  exit 2
fi
report=$(realpath "$1")
shift
cd "$(dirname "$0")/../.."
root=$PWD
if (( $# == 0 )); then
  set -- java python typescript rust python-otel
fi
for language in "$@"; do
  case $language in
    java|python|typescript|rust|python-otel) ;;
    *) echo "Unknown harness: $language" >&2; exit 2 ;;
  esac
done

mkdir -p rust/target/rust-parity
work=$(mktemp -d "$root/rust/target/rust-parity/harness.XXXXXXXX")
echo "Harness: $work"
echo "Report: $report"
mkdir "$work/tmp" "$work/logs" "$work/scripts"
export UV_LOCKED=1 PYTHONDONTWRITEBYTECODE=1
export SMITHY_ROOT_DIR="$root"
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source "$root/scripts/lib/resolve-smithy-build-versions.sh" "$root"
if [[ $SMITHPLATES_BIN != /* ]]; then
  SMITHPLATES_BIN=$(command -v "$SMITHPLATES_BIN")
fi
unset UV_PROJECT_ENVIRONMENT PYTHONPATH MYPYPATH VIRTUAL_ENV
unset SMITHYSTACHE_PYTHON_IMPL SMITHYSTACHE_PYTHON_SERVICE_TYPE
unset SMITHPLATES_TEST_POSTGRES_DSN

# The Rust and TypeScript runners locate their fixtures via git rev-parse.
git init -q "$work"
git ls-files -z language-test-harnesses example/typescript/package.json \
  scripts/lib/typescript.sh \
  'templates/python/tests/conftest.py' 'templates/python/tests/*/mypy-files.txt' \
  'templates/python/tests/*/test_*.py' 'templates/python/tests/*/stubs/*' \
  'templates/python/tests/*/fresh/test_*.py' \
  'templates/typescript/tests/*/tsconfig.json' 'templates/typescript/tests/*/*.test.ts' \
  ':!templates/*/tests/*/expected/**' |
  tar -cf - --null -T - | tar -xf - -C "$work"

stage() {
  local language=$1 case_dir key run destination path
  if [[ $language == python-otel ]]; then
    cp scripts/parity/build-telemetry.sh "$work/scripts/build-python-otel.sh"
    return
  fi
  for case_dir in templates/"$language"/tests/*/smithy; do
    case_dir=${case_dir%/smithy}
    key=$language/${case_dir##*/}
    [[ $key != python/http-additional-templates-path-collision ]] || continue
    run="$report/$key"
    destination="$work/$case_dir/expected"
    if [[ ! -f $run/status || $(< "$run/status") != 0 || ! -d $run/output ]]; then
      echo "Missing or failed generation: $key" >&2
      return 1
    fi
    if [[ $language == rust && ( ! -f $report/passed || ! -f $run/diff || -s $run/diff ) ]]; then
      echo "Incomplete or failed comparison: $key. Rerun ./validate --target rust" >&2
      return 1
    fi
    if [[ -n $(find "$run/output" ! -type d ! -type f -print -quit) ]]; then
      echo "Unexpected file type: $key" >&2
      return 1
    fi
    mkdir -p "$destination"
    cp -R "$run/output/." "$destination/"
    # Tests for APIs added after the Scala pin require fresh output.
    if [[ $language == python && -d $work/$case_dir/fresh ]]; then
      mv "$work/$case_dir"/fresh/test_*.py "$work/$case_dir/"
    fi
    # Require all Rust sources before Cargo and all derived SQL tests before discovery.
    local required=("$case_dir/expected/test/*/test_*_derived_sql.py")
    if [[ $language == rust ]]; then required=(--error-unmatch "$case_dir/expected"); fi
    git ls-files "${required[@]}" | while IFS= read -r path; do
      if [[ ! -f $work/$path || ( $language == rust && ! -s $work/$path ) ]]; then
        echo "Missing generated file: $path" >&2
        return 1
      fi
    done
  done
  if [[ $language == rust ]]; then touch "$work/language-test-harnesses/rust/.staged"; fi
}

failed=0
for language in "$@"; do
  echo "==> $language"
  set +e
  (set -e; stage "$language")
  status=$?
  set -e
  if (( status != 0 )); then
    failed=1
    continue
  fi
  for task in run-linters run-tests; do
    script="language-test-harnesses/$language/$task.sh"
    [[ $task != run-linters || ($language != python-otel && $language != java) ]] || continue
    log="$work/logs/$language-$task.log"
    if (
      cd "$work" || exit 1
      # tsx creates a Unix socket whose path must fit in sockaddr_un.
      if [[ $language != typescript ]]; then export TMPDIR="$work/tmp"; fi
      "./$script"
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
