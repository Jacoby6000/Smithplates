# Keep the Java Smithy CLI and OpenAPI dependencies on the same version.
# Usage: source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"
export SMITHY_VERSION=1.71.0
SMITHPLATES_BIN="${SMITHPLATES_BIN:-${1:?repo root required}/rust/target/debug/smithplates}"
if [[ "${SMITHPLATES_BIN}" == */* && "${SMITHPLATES_BIN}" != /* ]]; then
  SMITHPLATES_BIN="${1:?repo root required}/${SMITHPLATES_BIN}"
fi
export SMITHPLATES_BIN
