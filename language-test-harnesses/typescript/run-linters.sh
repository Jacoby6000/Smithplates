#!/usr/bin/env bash
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
source "${ROOT}/scripts/lib/typescript.sh"

TYPESCRIPT_PROJECT="${ROOT}/example/typescript"
shopt -s nullglob
configs=("${ROOT}"/templates/typescript/tests/*/tsconfig.json)
if [[ ${#configs[@]} -eq 0 ]]; then
  echo "error: no TypeScript fixtures found under ${ROOT}/templates/typescript/tests/*/tsconfig.json" >&2
  exit 1
fi

ensure_typescript_dependencies "${TYPESCRIPT_PROJECT}"
for config in "${configs[@]}"; do
  case_dir="$(dirname "${config}")"
  echo "==> $(basename "${case_dir}") / typescript tsc --noEmit"
  "${TYPESCRIPT_PROJECT}/node_modules/.bin/tsc" --noEmit --project "${config}"
done
