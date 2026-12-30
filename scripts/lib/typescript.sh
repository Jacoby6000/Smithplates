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
  shopt -s nullglob
  local -a configs=("$fixtures"/*/tsconfig.json) tests
  if [[ $task == lint && ${#configs[@]} == 0 ]]; then
    echo "error: no TypeScript fixtures found under $fixtures/*/tsconfig.json" >&2
    return 1
  fi
  ensure_typescript_dependencies "$project" || return
  for config in "${configs[@]}"; do
    dir=${config%/*}
    label="==> ${dir##*/} / typescript"
    if [[ $task == lint ]]; then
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
    echo "error: no TypeScript tests found alongside tsconfig.json under $fixtures" >&2
    return 1
  fi
}
