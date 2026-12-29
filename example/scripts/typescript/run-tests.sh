#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
./run-linters.sh
cd ../../typescript

shopt -s failglob
echo "==> example/typescript tests"
node_modules/.bin/tsx --test tests/*.test.ts
