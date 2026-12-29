#!/usr/bin/env bash
set -euo pipefail

# Called by the staged python-otel/run-tests.sh in place of the JVM plugin build.
root=${SMITHY_ROOT_DIR:?}
variant=${SMITHPLATES_OTEL_VARIANT:?}
# shellcheck source=scripts/lib/python-otel.sh
source "$root/scripts/lib/python-otel.sh"
target=$(otel_target "$variant")
if [[ $variant == default ]]; then
  # shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
  source "$root/scripts/lib/resolve-smithy-build-versions.sh" "$root"
  resolve_smithy "$root"
  "${SMITHY[@]}" ast --no-config --output build "$root"/rust/traits/models/*.smithy \
    "$root/example/python-otel/model" > model.json
fi

mkdir "$target"
otel_build_config "$root" "$variant" | jq -e '.plugins.smithplates' > "$target/settings.json"
output="$PWD/$target/build/smithy/source/smithplates"
"${SMITHPLATES_BIN:?}" --settings "$PWD/$target/settings.json" --output "$output" < model.json

for helper in "$root"/templates/python/src/telemetry/_otel*.py; do
  cmp "$helper" "$output/src/generated/smithplates/codegen/${helper##*/}"
done
if [[ $variant == default ]]; then
  # The metrics tests import helpers through their template package names.
  mkdir -p ../../templates/python/src/telemetry
  cp "$output"/src/generated/smithplates/codegen/_otel*.py ../../templates/python/src/telemetry/
fi
