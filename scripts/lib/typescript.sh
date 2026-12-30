# shellcheck shell=bash

ensure_typescript_dependencies() (
  cd "$1" || return 1
  if ! command -v npm >/dev/null 2>&1; then
    echo "error: npm not on PATH" >&2
    return 1
  fi
  [[ -d node_modules/axios && -x node_modules/.bin/tsx && -x node_modules/.bin/tsc ]] || npm install
)

run_typescript_fixtures() {
  local project="$1/example/typescript" fixtures="$1/templates/typescript/tests"
  local task=$2 config dir label found=0
  local -a tests
  local missing="no TypeScript fixtures found under $fixtures/*/tsconfig.json"
  if [[ $task == test ]]; then
    ensure_typescript_dependencies "$project" || return
    missing="no TypeScript tests found alongside tsconfig.json under $fixtures"
  fi
  shopt -s nullglob
  for config in "$fixtures"/*/tsconfig.json; do
    dir=${config%/*}
    label="==> ${dir##*/} / typescript"
    if [[ $task == lint ]]; then
      (( found )) || ensure_typescript_dependencies "$project" || return
      echo "$label tsc --noEmit"
      "$project/node_modules/.bin/tsc" --noEmit --project "$config" || return
    else
      tests=("$dir"/*.test.ts)
      (( ${#tests[@]} )) || continue
      echo "$label tests"
      "$project/node_modules/.bin/tsx" --tsconfig "$config" --test "${tests[@]}" || return
    fi
    found=1
  done
  if (( ! found )); then
    echo "error: $missing" >&2
    return 1
  fi
}
