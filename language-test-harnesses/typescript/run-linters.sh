#!/usr/bin/env bash
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
source "${ROOT}/scripts/lib/typescript.sh"

TYPESCRIPT_PROJECT="${ROOT}/example/typescript"
ensure_typescript_dependencies "${TYPESCRIPT_PROJECT}"

shopt -s nullglob
for config in "${ROOT}"/templates/typescript/tests/*/tsconfig.json; do
  case_dir="$(dirname "${config}")"
  echo "==> $(basename "${case_dir}") / typescript tsc --noEmit"
  "${TYPESCRIPT_PROJECT}/node_modules/.bin/tsc" --noEmit --project "${config}"
done
