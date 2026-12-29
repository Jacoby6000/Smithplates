#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck source=scripts/lib/smithy-build.sh
source "$ROOT/scripts/lib/smithy-build.sh"
# shellcheck source=scripts/lib/python-otel.sh
source "$ROOT/scripts/lib/python-otel.sh"

variant="${SMITHPLATES_OTEL_VARIANT:-default}"
work="$ROOT/language-test-harnesses/python-otel/$(otel_target "$variant")"
case "${1:-}" in
  ""|--reuse) ;;
  *) echo "Usage: $0 [--reuse]" >&2; exit 2 ;;
esac
prepare_generator
rm -rf "${work}"
mkdir -p "${work}"
cp -R example/python-otel/model "$work/"
otel_build_config "$ROOT" "$variant" > "$work/smithy-build.json.template"
generate_example "$work"
