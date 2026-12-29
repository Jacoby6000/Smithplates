#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export LC_ALL=C

python3 scripts/rust-parity/audit-baseline.py
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source scripts/lib/resolve-smithy-build-versions.sh "$PWD"
traits=(rust/traits/models/*.smithy)
fixtures=(templates/{java,python,rust,typescript}/tests/*/smithy)
classpath=$(smithy_classpath smithy-model)
java -cp "$classpath" scripts/rust-parity/Project.java "${traits[@]}" -- "${fixtures[@]}"

root=rust/target/fixtures
# Only consumer templates require source migration. Preserve the projected
# model and baseline settings separately for comparison with Scala.
for views in rust/generator/templates/external/*/outputs.json; do
  [[ -f "$views" ]] || continue
  dir=${views%/outputs.json}
  settings="$root/python/${dir##*/}/settings.json"
  mv "$settings" "${settings%/*}/scala-settings.json"
  jq -e --arg dir "$dir" '
    .python.enableExternalTemplates = true |
    walk(if type == "object" and has("additionalTemplatesDirectory")
         then .additionalTemplatesDirectory = $dir else . end)
  ' "${settings%/*}/scala-settings.json" > "$settings"
done
git rev-parse HEAD > "$root/revision"
git ls-files 'templates/*/tests/*/expected/*' > "$root/expected.paths"
echo "${#fixtures[@]} models and settings in $root; $(wc -l < "$root/expected.paths") tracked golden files"
