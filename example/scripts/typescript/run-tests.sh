#!/usr/bin/env bash
# Run tests for example/typescript.
set -euo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/common.sh"

ensure_typescript_dependencies "${EXAMPLE_ROOT}"
cd "${EXAMPLE_ROOT}"

echo "==> example/typescript typecheck"
npx tsc --noEmit

echo "==> example/typescript tests"
npx tsx --test tests/*.test.ts
