#!/usr/bin/env bash
# Compare freshly generated trees with tracked files. Accept one quoted fixture glob.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=scripts/lib/validate-actions.sh
source scripts/lib/validate-actions.sh

report=()
if [[ ${1:-} == --report-dir && $# -ge 2 ]]; then
  report=("$1" "$2")
  shift 2
fi
if (( $# > 1 )); then
  echo "usage: $0 [--report-dir PATH] ['language/fixture-glob']" >&2
  exit 2
fi
target=${SMITHYSTACHE_VALIDATE_TARGET:-all}
case "$target" in
  all|templates) pattern='*' ;;
  python|rust|typescript) pattern="$target/*" ;;
  python/db|python/db/sqlite|python/db/postgres) pattern='python/sql-*' ;;
  python/api|python/http|python/api/fastapi) pattern='python/http-*' ;;
  *) echo "error: invalid golden target: $target" >&2; exit 2 ;;
esac

smithystache_validate_build_generator
./scripts/parity/project.sh
./scripts/parity/compare.sh "${report[@]}" "${1:-$pattern}"
