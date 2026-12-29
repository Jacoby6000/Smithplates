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

normalize() (
  case "$1" in
    python)
      cd language-test-harnesses/python || exit 1
      uv run --locked ruff check --fix --config pyproject.toml "$2" || exit 1
      uv run --locked ruff format --config pyproject.toml "$2"
      ;;
    rust)
      cd language-test-harnesses/rust || exit 1
      shopt -s globstar nullglob
      files=("$2"/**/*.rs)
      if (( ${#files[@]} )); then
        rustfmt --edition 2024 "${files[@]}"
      fi
      ;;
  esac
)

compare() {
  local key=$1 expected=$2 run=$3
  local input="rust/target/fixtures/$key" actual="$run/output" status=0
  if [[ ! -s "$input/model.json" || ! -s "$input/settings.json" ]]; then
    echo "Missing $input inputs. Run scripts/parity/project.sh first."
    return 1
  fi
  mkdir "$actual" || return 1
  "$binary" --settings "$input/settings.json" --output "$actual" \
    < "$input/model.json" > "$run/stdout" 2> "$run/stderr" || status=$?
  echo "$status" > "$run/status"
  if [[ "$key" == python/http-additional-templates-path-collision ]]; then
    if (( status == 0 )) || ! grep -Fq 'Duplicate resolved output path' "$run/stderr"; then
      echo "Expected failure with 'Duplicate resolved output path' on stderr; exit $status"
      return 1
    fi
    diff -u /dev/null <(find "$actual" -mindepth 1 ! -type d)
    return
  fi
  if (( status != 0 )); then
    echo "Generator exited $status; see stderr"
    return 1
  fi

  git -C "$expected" ls-files | sort > "$run/expected.paths" || return 1
  find "$actual" -mindepth 1 ! -type d -printf '%P\n' | sort > "$run/actual.paths" || return 1
  local path reference different=0
  diff -u "$run/expected.paths" "$run/actual.paths" || different=1
  if [[ ! -s "$run/expected.paths" || -n "$(find "$actual" ! -type d ! -type f -print -quit)" ]]; then
    echo "Expected a nonempty tree of regular files"
    return 1
  fi
  normalize "${key%%/*}" "$actual" > "$run/format.log" 2>&1 || {
    echo "Formatter failed; see format.log"
    return 1
  }
  # Require the exact additions to these pinned Scala fixtures, including
  # their paths. Keep the generated output intact for the language harness.
  local delta=
  case "$key" in
    python/sql-derive-select-one-join-json-columns|python/sql-json-model-collections|\
    python/sql-json-nested-structure-closure|python/sql-json-structs-containing-unions)
      delta="scripts/parity/sql-unions/${key#python/}.diff"
      : > "$run/changes" || return 1
      ;;
  esac
  while IFS= read -r path; do
    [[ -f "$actual/$path" ]] || continue
    if [[ -n "$delta" ]]; then
      diff -U0 --label "scala/$path" --label "rust/$path" "$expected/$path" "$actual/$path" \
        >> "$run/changes" || [[ $? == 1 ]] || return 1
      continue
    fi
    reference="$expected/$path"
    if [[ -f "$report/reviewed/$reference.sha256" ]]; then
      local digest
      digest=$(sha256sum "$actual/$path") || return 1
      [[ ${digest%% *} == "$(< "$report/reviewed/$reference.sha256")" ]] && continue
      echo "Changed typed client: $path"
      different=1
    elif [[ -f "$report/reviewed/$reference" ]]; then
      reference="$report/reviewed/$reference"
    fi
    diff -u "$reference" "$actual/$path" || different=1
  done < "$run/expected.paths"
  if [[ -n "$delta" ]]; then
    diff -u "$delta" "$run/changes" || different=1
  fi
  return "$different"
}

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
total=0 failed=0
for source in templates/{java,python,rust,typescript}/tests/*/smithy; do
  fixture=${source%/smithy}
  language=${fixture#templates/}
  key=${language%%/*}/${fixture##*/}
  # shellcheck disable=SC2053  # The argument is a glob.
  [[ "$key" == $pattern ]] || continue
  total=$((total + 1))
  mkdir -p "$report/$key"
  if compare "$key" "$fixture/expected" "$report/$key" > "$report/$key/diff" 2>&1; then
    echo "PASS $key"
  else
    echo "FAIL $key (see $key/diff)"
    head -n 40 "$report/$key/diff"
    for log in stderr format.log; do
      if [[ -s "$report/$key/$log" ]]; then head -n 12 "$report/$key/$log"; fi
    done
    failed=$((failed + 1))
  fi
done
if (( total == 0 )); then
  echo "No fixtures match $pattern" >&2
  exit 2
fi
echo "$failed failed out of $total"
(( failed == 0 ))
# The generator status and an empty diff can both exist before comparison finishes.
: > "$report/passed"
