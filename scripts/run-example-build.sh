#!/usr/bin/env bash
# Regenerate example reference project artifacts.
#
# Usage:
#   scripts/run-example-build.sh all
#   scripts/run-example-build.sh python
#   scripts/run-example-build.sh python-otel
#   scripts/run-example-build.sh typescript
#   scripts/run-example-build.sh openapi-reference-python
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

OPENAPI_GENERATOR_VERSION="7.12.0"

usage() {
  cat <<'EOF' >&2
usage: scripts/run-example-build.sh all
       scripts/run-example-build.sh python
       scripts/run-example-build.sh python-otel
       scripts/run-example-build.sh typescript
       scripts/run-example-build.sh openapi-reference-python
EOF
  exit 2
}

# shellcheck source=scripts/lib/smithy-build.sh
source "$ROOT/scripts/lib/smithy-build.sh"

format_generated_python() {
  local example_dir=$1
  shift
  local path

  if [[ ! -f "${example_dir}/pyproject.toml" ]]; then
    return 0
  fi

  (
    cd "${example_dir}"
    export UV_LOCKED=1
    uv sync
    for path in "$@"; do
      if [[ -d "${path}" ]]; then
        echo "==> ${example_dir#"${ROOT}/"} ruff check --fix ${path}"
        uv run --group dev ruff check --fix --config pyproject.toml "${path}"
        echo "==> ${example_dir#"${ROOT}/"} ruff format ${path}"
        uv run --group dev ruff format --config pyproject.toml "${path}"
      fi
    done
  )
}

# shellcheck source=example/scripts/sync-python.sh
source "$ROOT/example/scripts/sync-python.sh"

build_python_example() {
  local example_dir="${ROOT}/example/python"
  generate_example "${example_dir}"
  sync_smithplates_output "${example_dir}"
  format_generated_python "${example_dir}" src/generated tests
}

build_typescript_example() {
  local example_dir="${ROOT}/example/typescript"
  generate_example "${example_dir}"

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

resolve_openapi_generator_jar() {
  local cache_directory="${XDG_CACHE_HOME:-${HOME}/.cache}/smithystache"
  local jar_path="${cache_directory}/openapi-generator-cli-${OPENAPI_GENERATOR_VERSION}.jar"

  mkdir -p "${cache_directory}"
  if [[ ! -f "${jar_path}" ]]; then
    local download_url="https://repo1.maven.org/maven2/org/openapitools/openapi-generator-cli/${OPENAPI_GENERATOR_VERSION}/openapi-generator-cli-${OPENAPI_GENERATOR_VERSION}.jar"
    echo "==> downloading OpenAPI Generator ${OPENAPI_GENERATOR_VERSION}" >&2
    curl -fsSL "${download_url}" -o "${jar_path}"
  fi
  printf '%s' "${jar_path}"
}

build_openapi_reference_example() {
  local example_dir="${ROOT}/example/openapi-reference-python"
  local build="${example_dir}/build/smithy"
  local model="${build}/stage/project/model.json"
  local open_api_spec="${build}/source/openapi/Petstore.openapi.json"

  echo "==> example/openapi-reference-python stage OpenAPI model"
  rm -rf "${build}"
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
  "${ROOT}/scripts/render-smithy-build.sh" "${example_dir}"
  "${SMITHY[@]}" build -c "${example_dir}/smithy-build.json" \
    --plugin openapi --output "${build}" "${model}"
  test -s "${open_api_spec}"

  local target_spec="${example_dir}/openapi/openapi.json"
  mkdir -p "$(dirname "${target_spec}")"
  cp "${open_api_spec}" "${target_spec}"

  local generator_jar
  generator_jar="$(resolve_openapi_generator_jar)"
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
  if [[ "${SMITHYSTACHE_EXAMPLE_BUILD_DONE:-}" == "1" ]]; then
    echo "==> example build skipped (already completed)"
    return 0
  fi

  [[ $# -eq 1 ]] || usage
  case "$1" in
    all|python|python-otel|typescript|openapi-reference-python) ;;
    *) usage ;;
  esac
  prepare_generator

  case "$1" in
    all)
      build_python_example
      build_typescript_example
      build_openapi_reference_example
      ;;
    python)
      build_python_example
      ;;
    python-otel)
      generate_example "${ROOT}/example/python-otel"
      ;;
    typescript)
      build_typescript_example
      ;;
    openapi-reference-python)
      build_openapi_reference_example
      ;;
  esac

  export SMITHYSTACHE_EXAMPLE_BUILD_DONE=1
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
