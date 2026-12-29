#!/usr/bin/env bash
# Compare freshly generated trees with tracked files. Accept one quoted fixture glob.
set -euo pipefail
cd "$(dirname "$0")/../rust"
exec cargo xtask golden "$@"
