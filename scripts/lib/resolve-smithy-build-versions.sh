# shellcheck shell=bash
# Usage: source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"
SMITHY_VERSION=$(<"${1:?repo root required}/scripts/lib/smithy-version")
export SMITHY_VERSION
if [[ ${COURSIER:-} == */* && $COURSIER != /* ]]; then
  COURSIER="$1/$COURSIER"
fi
SMITHPLATES_BIN="${SMITHPLATES_BIN:-rust/target/debug/smithplates}"
if [[ "${SMITHPLATES_BIN}" == */* && "${SMITHPLATES_BIN}" != /* ]]; then
  SMITHPLATES_BIN="$1/${SMITHPLATES_BIN}"
fi
export SMITHPLATES_BIN

run_coursier() {
  local launcher=${COURSIER:-coursier}
  if [[ -z ${COURSIER:-} ]] && command -v cs >/dev/null; then launcher=cs; fi
  "$launcher" "$@"
}

smithy_classpath() {
  run_coursier fetch --classpath "software.amazon.smithy:$1:$SMITHY_VERSION"
}

resolve_smithy() {
  local classpath version bin=${SMITHY_BIN:-smithy}
  if [[ -n ${SMITHY_BIN:-} ]] || command -v smithy >/dev/null; then
    if [[ $bin == */* && $bin != /* ]]; then bin="$1/$bin"; fi
    SMITHY=("$bin")
  else
    classpath=$(smithy_classpath smithy-cli)
    SMITHY=(java -cp "$classpath" software.amazon.smithy.cli.SmithyCli)
  fi
  if ! version=$("${SMITHY[@]}" --version) || [[ $version != "$SMITHY_VERSION" ]]; then
    echo "error: expected Java Smithy CLI $SMITHY_VERSION, got ${version:-no version}" >&2
    return 1
  fi
}
