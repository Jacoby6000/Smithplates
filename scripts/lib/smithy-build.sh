# shellcheck shell=bash

prepare_generator() {
  if [[ -z "${SMITHPLATES_BIN:-}" ]]; then
    (cd rust && cargo build --locked --bin smithplates --target-dir target)
  fi
  # shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
  source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"
  if ! command -v "${SMITHPLATES_BIN}" >/dev/null; then
    echo "error: missing executable: ${SMITHPLATES_BIN}" >&2
    exit 1
  fi

  resolve_smithy "$ROOT"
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
