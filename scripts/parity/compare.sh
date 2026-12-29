#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "Usage: $0 [--report-dir PATH] ['language/fixture-glob']" >&2
  exit 2
}

report=''
pattern=''
while (( $# )); do
  case "$1" in
    --report-dir)
      [[ -z $report && -n ${2:-} && $2 != -* && $2 != *[[:cntrl:]]* && /$2/ != */../* ]] || usage
      report=$(realpath -ms -- "$2")
      shift
      ;;
    -*) usage ;;
    *) [[ -z $pattern ]] || usage; pattern=${1:-'*'} ;;
  esac
  shift
done
pattern=${pattern:-'*'}

cd "$(dirname "$0")/../.."
export LC_ALL=C SMITHY_ROOT_DIR="$PWD"
binary=${SMITHPLATES_BIN:-rust/target/debug/smithplates}
if ! command -v -- "$binary" >/dev/null; then
  echo "Missing executable: $binary" >&2
  exit 2
fi

if [[ -z $report ]]; then
  mkdir -p rust/target/rust-parity
  report=$(mktemp -d "$PWD/rust/target/rust-parity/run.XXXXXXXX")
elif [[ $report != "$(realpath -m -- "$report")" ]] || ! mkdir -m 700 -- "$report"; then
  echo "Report must be a new directory without symlinks: $report" >&2
  exit 2
fi
echo "Report: $report"
scratch=$(mktemp -d "$report/.scratch.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
export UV_PROJECT_ENVIRONMENT="$scratch/venv" RUFF_CACHE_DIR="$scratch/ruff"
python3 scripts/parity/strict-httpx.py "$report/reviewed"
keys=()
for source in templates/{java,python,rust,typescript}/tests/*/smithy; do
  fixture=${source%/smithy}
  language=${fixture#templates/}
  key=${language%%/*}/${fixture##*/}
  # shellcheck disable=SC2053  # The argument is a glob.
  [[ "$key" == $pattern ]] || continue
  keys+=("$key")
done
if (( ${#keys[@]} == 0 )); then
  echo "No fixtures match $pattern" >&2
  exit 2
fi
python3 scripts/parity/compare.py "$binary" "$report" "${keys[@]}"
# The generator status and an empty diff can both exist before comparison finishes.
: > "$report/passed"
