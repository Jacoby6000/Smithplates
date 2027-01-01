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

http_helpers=(_otel.py _otel_http.py _otel_server.py _otel_websocket.py)
db_helpers=(_otel.py _otel_db.py _otel_db_metrics.py)
for helper in "${http_helpers[@]}"; do
  cmp "$root/templates/python/src/http/telemetry/$helper" "$output/src/generated/smithplates/codegen/$helper"
done
for helper in "${db_helpers[@]}"; do
  cmp "$root/templates/python/src/db/telemetry/$helper" "$output/src/generated/smithplates/codegen/$helper"
done
if [[ $variant == default ]]; then
  # The metrics tests import helpers through their provider template package names.
  mkdir -p ../../templates/python/src/http/telemetry ../../templates/python/src/db/telemetry
  for helper in "${http_helpers[@]}"; do
    cp "$output/src/generated/smithplates/codegen/$helper" "../../templates/python/src/http/telemetry/$helper"
  done
  for helper in "${db_helpers[@]}"; do
    cp "$output/src/generated/smithplates/codegen/$helper" "../../templates/python/src/db/telemetry/$helper"
  done
fi
