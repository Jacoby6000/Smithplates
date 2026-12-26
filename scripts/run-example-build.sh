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

prepare_generator() {
  if [[ -z "${SMITHPLATES_BIN:-}" ]]; then
    (cd rust && cargo build --locked --bin smithplates --target-dir target)
  fi
  # shellcheck source=lib/resolve-smithy-build-versions.sh
  source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"
  if ! command -v "${SMITHPLATES_BIN}" >/dev/null; then
    echo "error: missing executable: ${SMITHPLATES_BIN}" >&2
    exit 1
  fi

  local classpath smithy_bin="${SMITHY_BIN:-smithy}"
  if [[ -n "${SMITHY_BIN:-}" ]] || command -v smithy >/dev/null; then
    if [[ "${smithy_bin}" == */* && "${smithy_bin}" != /* ]]; then
      smithy_bin="${ROOT}/${smithy_bin}"
    fi
    SMITHY=("${smithy_bin}")
  else
    classpath="$(coursier fetch --classpath "software.amazon.smithy:smithy-cli:${SMITHY_VERSION}")"
    SMITHY=(java -cp "${classpath}" software.amazon.smithy.cli.SmithyCli)
  fi
  if [[ "$("${SMITHY[@]}" --version)" != "${SMITHY_VERSION}" ]]; then
    echo "error: expected Java Smithy CLI ${SMITHY_VERSION}" >&2
    exit 1
  fi
}

run_smithy_build() {
  local example_dir=$1
  echo "==> ${example_dir#"${ROOT}/"} smithy build"
  (
    cd "${example_dir}"
    "${SMITHY[@]}" build --projection source --plugin smithplates --output build/smithy
  )
}

generate_example() {
  local example_dir=$1
  rm -rf "${example_dir}/build/smithy"
  "${ROOT}/scripts/render-smithy-build.sh" "${example_dir}"
  run_smithy_build "${example_dir}"
}

format_generated_python() {
  local example_dir=$1
  shift
  local path

  if [[ ! -f "${example_dir}/pyproject.toml" ]]; then
    return 0
  fi

  (
    cd "${example_dir}"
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

validate_smithplates_build_output() {
  local build_root=$1
  local generated="${build_root}/src/generated"
  local legacy_path

  if [[ ! -d "${generated}" ]]; then
    echo "error: missing Smithplates generated output at ${generated}" >&2
    exit 1
  fi

  for legacy_path in db http; do
    if [[ -d "${generated}/${legacy_path}" ]]; then
      echo "error: Smithy build emitted legacy template-layout output at src/generated/${legacy_path}/" >&2
      exit 1
    fi
  done

  if [[ -d "${build_root}/tests/db" ]]; then
    echo "error: Smithy build emitted legacy generated tests under tests/db/" >&2
    exit 1
  fi
}

sync_smithplates_output() {
  local example_dir=$1
  local build_root="${example_dir}/build/smithy/source/smithplates"

  if [[ ! -d "${build_root}" ]]; then
    echo "error: missing Smithplates build output at ${build_root}" >&2
    exit 1
  fi

  validate_smithplates_build_output "${build_root}"

  rm -rf "${example_dir}/src/generated"
  cp -a "${build_root}/src/generated" "${example_dir}/src/"

  rm -rf "${example_dir}/tests/petstore" "${example_dir}/tests/db"
  if [[ -d "${build_root}/tests/petstore" ]]; then
    cp -a "${build_root}/tests/petstore" "${example_dir}/tests/"
  fi
  if [[ -f "${build_root}/tests/conftest.py" ]]; then
    cp -a "${build_root}/tests/conftest.py" "${example_dir}/tests/conftest.py"
  fi

  if [[ -d "${build_root}/db" ]]; then
    mkdir -p "${example_dir}/db"
    cp -a "${build_root}/db/." "${example_dir}/db/"
  fi
}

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
