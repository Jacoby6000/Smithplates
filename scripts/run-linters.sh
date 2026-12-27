#!/usr/bin/env bash
# Check the Rust workspace and/or checked-in language fixtures.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=scripts/lib/validate-target.sh
source scripts/lib/validate-target.sh

lint_generator() (
  cd rust
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
)

lint_templates() {
  local target=$1 language
  local -a languages
  case "$target" in
    all|templates) languages=(python typescript rust) ;;
    python|python/db|python/db/sqlite|python/db/postgres) languages=(python) ;;
    typescript|rust) languages=("$target") ;;
    *) echo "error: invalid template target: $target" >&2; exit 2 ;;
  esac
  smithystache_validate_apply_python_target_env "$target"
  for language in "${languages[@]}"; do
    echo "==> $language template linters"
    "./language-test-harnesses/$language/run-linters.sh"
  done
}

case "${1:-all}" in
  all) lint_generator; lint_templates all ;;
  plugin|generator) lint_generator ;;
  templates) lint_templates "${SMITHYSTACHE_VALIDATE_TARGET:-all}" ;;
  *) lint_templates "$1" ;;
esac
