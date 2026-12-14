#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
version=${1:?Pass a published Smithplates version}
jq --arg version "$version" '
  del(.maven.repositories)
  | .maven.dependencies = ["com.jacoby6000:smithplates-plugin:" + $version]
' smithy-build.json.template > smithy-build.json
smithy build
