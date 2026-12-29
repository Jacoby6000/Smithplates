#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../../typescript"
# shellcheck source=scripts/lib/typescript.sh
source ../../scripts/lib/typescript.sh

shopt -s globstar nullglob
files=(src/generated/**/*.ts)
if (( ${#files[@]} == 0 )); then
  echo "error: no TypeScript files found under $PWD/src/generated" >&2
  exit 1
fi

ensure_typescript_dependencies "$PWD"
echo "==> example/typescript tsc --noEmit"
node_modules/.bin/tsc --noEmit
