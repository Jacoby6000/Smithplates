#!/usr/bin/env bash
set -euo pipefail

# Called by the staged python-otel/run-tests.sh in place of the JVM plugin build.
root=${SMITHY_ROOT_DIR:?}
variant=${SMITHPLATES_OTEL_VARIANT:?}
target=target
case "$variant" in
  default)
    classpath=$(coursier fetch --classpath software.amazon.smithy:smithy-cli:1.71.0)
    java -cp "$classpath" software.amazon.smithy.cli.SmithyCli ast --no-config \
      --output build "$root"/rust/traits/models/*.smithy "$root/example/python-otel/model" > model.json
    ;;
  metrics|traces|httpx2) target="target-$variant" ;;
  *) echo "Unknown telemetry variant: $variant" >&2; exit 2 ;;
esac

mkdir "$target"
jq -e --arg variant "$variant" '
  .plugins.smithplates |
  if $variant == "httpx2" then .python.http.client.httpLibrary = "httpx2"
  elif $variant == "metrics" or $variant == "traces" then
    .python.openTelemetry += {metrics: ($variant == "metrics"), traces: ($variant == "traces")}
  else . end
' "$root/example/python-otel/smithy-build.json.template" > "$target/settings.json"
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
