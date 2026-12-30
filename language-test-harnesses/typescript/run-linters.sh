#!/usr/bin/env bash
set -euo pipefail
root=$(git rev-parse --show-toplevel)
source "$root/scripts/lib/typescript.sh"
run_typescript_fixtures "$root" lint
