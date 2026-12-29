# shellcheck shell=bash

ensure_typescript_dependencies() (
  local project_dir="$1"
  cd "${project_dir}" || return 1
  if ! command -v npm >/dev/null 2>&1; then
    echo "error: npm not on PATH" >&2
    return 1
  fi
  if [[ ! -d node_modules/axios || ! -x node_modules/.bin/tsx || ! -x node_modules/.bin/tsc ]]; then
    npm install
  fi
)
