#!/usr/bin/env bash
# Regenerate example reference project artifacts.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

# shellcheck source=scripts/lib/smithy-build.sh
source "$ROOT/scripts/lib/smithy-build.sh"
# shellcheck source=example/scripts/sync-python.sh
source "$ROOT/example/scripts/sync-python.sh"

build_python_example() (
  run_smithy_build "$1"
  sync_smithplates_output "$1"
  cd "$1"
  echo "==> example/python ruff check --fix and format src/generated tests"
  uv run --locked --group dev ruff check --fix --config pyproject.toml src/generated tests
  uv run --locked --group dev ruff format --config pyproject.toml src/generated tests
)

build_typescript_example() {
  local example_dir=$1
  run_smithy_build "$example_dir"

  local build_root="${example_dir}/build/smithy/source/smithplates"
  if [[ ! -d "${build_root}/src/generated" ]]; then
    echo "error: missing Smithplates generated output at ${build_root}/src/generated" >&2
    exit 1
  fi

  rm -rf "${example_dir}/src/generated"
  cp -a "${build_root}/src/generated" "${example_dir}/src/"

  if [[ -d "${build_root}/tests" ]]; then
    rm -rf "${example_dir}/tests/generated"
    cp -a "${build_root}/tests" "${example_dir}/tests/generated"
  fi
}

build_openapi_reference_example() {
  local example_dir=$1
  local build="${example_dir}/build/smithy"
  local model="${build}/stage/project/model.json"
  local open_api_spec="${build}/source/openapi/Petstore.openapi.json"

  echo "==> example/openapi-reference-python stage OpenAPI model"
  mkdir -p "${build}"
  cat > "${build}/stage.json" <<'JSON'
{
  "version": "1.0",
  "projections": {
    "stage": {
      "transforms": [{"name": "flattenAndRemoveMixins"}],
      "plugins": {
        "run::project": {"command": ["${SMITHPLATES_BIN}", "--openapi"]}
      }
    }
  }
}
JSON
  "${SMITHY[@]}" build -c "${build}/stage.json" --projection stage --output "${build}" \
    example/petstore-smithy-spec/petstore/api rust/traits/models/smithplates.codegen.http*.smithy
  test -s "${model}"

  # Only the child process's model contains the OpenAPI transformations.
  "${SMITHY[@]}" build -c "${example_dir}/smithy-build.json" \
    --plugin openapi --output "${build}" "${model}"
  test -s "${open_api_spec}"

  local target_spec="${example_dir}/openapi/openapi.json"
  mkdir -p "${example_dir}/openapi"
  cp "${open_api_spec}" "${target_spec}"

  local version=7.12.0 cache="${XDG_CACHE_HOME:-$HOME/.cache}/smithystache"
  local generator_jar="$cache/openapi-generator-cli-$version.jar"
  if [[ ! -f $generator_jar ]]; then
    mkdir -p "$cache"
    echo "==> downloading OpenAPI Generator $version" >&2
    curl -fsSL "https://repo1.maven.org/maven2/org/openapitools/openapi-generator-cli/$version/${generator_jar##*/}" \
      -o "$generator_jar"
  fi

  local client_output="${example_dir}/src/generated/client"
  rm -rf "${client_output}"
  mkdir -p "${client_output}"

  echo "==> example/openapi-reference-python OpenAPI Generator client"
  java -jar "${generator_jar}" generate \
    -i "${target_spec}" \
    -g python \
    -o "${client_output}" \
    --package-name petstore_client \
    --additional-properties generateSourceCodeOnly=true,library=asyncio,hideGenerationTimestamp=true
}

main() {
  local selection=${1:-} projects=(python typescript openapi-reference-python python-otel)
  local dirs=() project dir
  for project in "${projects[@]}"; do
    if [[ $selection == "$project" || ( $selection == all && $project != python-otel ) ]]; then
      dirs+=("$ROOT/example/$project")
    fi
  done
  if (( $# != 1 || ${#dirs[@]} == 0 )); then
    local IFS='|'
    echo "usage: scripts/run-example-build.sh <all|${projects[*]}>" >&2
    return 2
  fi

  prepare_generator
  for dir in "${dirs[@]}"; do
    rm -rf "$dir/build/smithy"
  done
  "$ROOT/scripts/render-smithy-build.sh" "${dirs[@]}"
  for dir in "${dirs[@]}"; do
    case ${dir##*/} in
      python) build_python_example "$dir" ;;
      typescript) build_typescript_example "$dir" ;;
      python-otel) run_smithy_build "$dir" ;;
      openapi-reference-python) build_openapi_reference_example "$dir" ;;
    esac
  done
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
