#!/usr/bin/env bash
# Exercise both telemetry entry points and comparison reports without a toolchain build.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
unset SMITHPLATES_CLIENT_CACHE SMITHPLATES_CLIENT_MATCH
bash "$root/scripts/tests/harnesses.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir -p bin example/python-otel language-test-harnesses/{python-otel,rust} templates
cp -R "$root/scripts" .
cp -R "$root"/example/python-otel/{model,smithy-build.json.template} example/python-otel/
cp "$root/language-test-harnesses/python-otel/run-tests.sh" language-test-harnesses/python-otel/
cp -R "$root"/templates/{java,rust} templates/
cp "$root"/language-test-harnesses/rust/run-*.sh language-test-harnesses/rust/
ln -s "$root/templates/python" templates/python
git init -q
git add language-test-harnesses templates/{java,rust}

cat > bin/smithy <<'SH'
#!/usr/bin/env bash
set -eu
case "$1" in
  --version) echo "$SMITHY_VERSION" ;;
  build)
    [[ $* == 'build --projection source --plugin smithplates --output build/smithy' ]]
    jq -e '.plugins["run::smithplates"].command == ["smithplates", "--settings", "build/smithy/settings.json"]' smithy-build.json >/dev/null
    ;;
  ast) [[ $2 == --no-config && -d ${!#} ]]; echo projected ;;
  *) exit 1 ;;
esac
SH
cat > bin/smithplates <<'SH'
#!/usr/bin/env bash
set -eu
[[ $1 == --settings && -s $2 && $3 == --output ]]
if [[ $2 == rust/target/fixtures/* ]]; then
  if [[ $FIXTURE == interrupted ]]; then kill -TERM "$$"; fi
  cp -R "$FIXTURE/expected/." "$4/"
else
  grep -Fxq projected
  destination="$4/src/generated/smithplates/codegen"
  mkdir -p "$destination"
  cp "$SMITHY_ROOT_DIR"/templates/python/src/http/telemetry/_otel*.py "$destination/"
  cp "$SMITHY_ROOT_DIR"/templates/python/src/db/telemetry/_otel*.py "$destination/"
fi
SH
chmod +x bin/*
ln -s "$(type -P false)" bin/cargo
ln -s "$(type -P true)" bin/uv
export PATH="$PWD/bin:$PATH" SMITHY_BIN=bin/smithy SMITHPLATES_BIN=smithplates

(
  # shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
  source scripts/lib/resolve-smithy-build-versions.sh "$PWD"
  unset COURSIER
  cat > bin/coursier <<'SH'
#!/bin/sh
echo "${0##*/} $*"
SH
  chmod +x bin/coursier
  expected="fetch --classpath software.amazon.smithy:smithy-model:$(<scripts/lib/smithy-version)"
  [[ $(PATH=$PWD/bin smithy_classpath smithy-model) == "coursier $expected" ]]
  ln -s coursier bin/cs
  [[ $(smithy_classpath smithy-model) == "cs $expected" ]]
  [[ $(COURSIER=coursier smithy_classpath smithy-model) == "coursier $expected" ]]
  COURSIER=./bin/coursier
  checkout=$PWD
  cd templates
  # shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
  source "$checkout/scripts/lib/resolve-smithy-build-versions.sh" "$checkout"
  [[ $(smithy_classpath smithy-model) == "coursier $expected" ]]
)

reject() {
  if "$@" > failure.log 2>&1; then echo "Unexpected success: $*" >&2; exit 1; fi
}

compare="$work/scripts/parity/compare.sh"
input=rust/target/fixtures/java/sql-entities
mkdir -p "$input"
echo '{}' | tee "$input/model.json" > "$input/settings.json"
(cd bin && FIXTURE=templates/java/tests/sql-entities "$compare" --report-dir 'new report' 'java/sql-*')
report="$work/bin/new report"
[[ $(< "$report/java/sql-entities/status") == 0 ]]
ln -s "$report" link
reject "$compare" --report-dir
reject "$compare" --report-dir unused --report-dir other
for path in '' "$report" link/child link/../child --report-dir; do
  reject "$compare" --report-dir "$path" 'java/*'
done
[[ ! -e "$report/child" && ! -e child ]]
reject "$compare" --report-dir failed 'missing/*'
grep -q 'No fixtures match' failure.log
SMITHPLATES_BIN=false reject "$compare" 'java/*'
grep -q 'Generator exited 1' rust/target/rust-parity/run.*/java/sql-entities/diff
FIXTURE=interrupted reject "$compare" --report-dir interrupted 'java/*'
[[ $(< interrupted/java/sql-entities/status) == 143 && ! -e interrupted/passed ]]

# A zero generator status cannot mask a changed byte or an untracked output.
mkdir bad
cp -R templates/java/tests/sql-entities/expected bad/
echo changed > bad/expected/db/v1_initial_schema.sql
touch bad/expected/extra
FIXTURE=bad reject "$compare" --report-dir mismatch 'java/*'
case_dir=mismatch/java/sql-entities
[[ $(< "$case_dir/status") == 0 && ! -e mismatch/passed ]]
grep -Fxq 'Extra: extra' "$case_dir/diff"
grep -Fxq '+changed' "$case_dir/diff"

ln -s missing bad/expected/$'broken\xff'
FIXTURE=bad reject "$compare" --report-dir unsafe 'java/*'
case_dir=unsafe/java/sql-entities
cmp "$report/java/sql-entities/expected.paths" "$case_dir/expected.paths"
LC_ALL=C grep -Fxq $'broken\xff' "$case_dir/actual.paths"
grep -q '1 failed out of 1' failure.log
[[ ! -e "$case_dir/format.log" && ! -e unsafe/passed ]]

SMITHYSTACHE_VALIDATE_TARGET=templates scripts/parity/run-harnesses.sh "$report" python-otel
staged=(rust/target/rust-parity/harness.*/language-test-harnesses/python-otel)
for variant in default httpx2 metrics traces; do
  SMITHPLATES_OTEL_VARIANT=$variant scripts/build-python-otel.sh
  target=target
  if [[ $variant != default ]]; then target+="-$variant"; fi
  settings="${staged[0]}/$target/settings.json"
  cmp "$settings" "language-test-harnesses/python-otel/$target/build/smithy/settings.json"
  jq -e --arg v "$variant" '
    .python | .http.client.httpLibrary == (if $v == "httpx2" then "httpx2" else "httpx" end)
    and .openTelemetry == (if $v == "metrics" or $v == "traces" then
      {enabled:true, metrics:($v == "metrics"), traces:($v == "traces")} else {enabled:true} end)
  ' "$settings" >/dev/null
done
SMITHPLATES_OTEL_VARIANT=invalid reject scripts/build-python-otel.sh
SMITHY_BIN=false reject scripts/build-python-otel.sh
grep -q 'expected Java Smithy CLI' failure.log

key=rust/http-json-client-api
mkdir -p rust/target/fixtures/rust
cp -R "$input" "rust/target/fixtures/$key"
ln -s "$(type -P true)" bin/rustfmt
FIXTURE=templates/rust/tests/http-json-client-api "$compare" --report-dir rust-report "$key"
rm bin/cargo
cat > bin/cargo <<'SH'
#!/bin/sh
set -eu
root=$(git rev-parse --show-toplevel)
[ "$root" != "$SMITHY_ROOT_DIR" ]
[ "$CARGO_TARGET_DIR" = "$root/target/language-test-harnesses/rust" ]
[ "$CARGO_BUILD_BUILD_DIR" = "$CARGO_TARGET_DIR" ]
echo "$CARGO_BUILD_BUILD_DIR" >> "$SMITHY_ROOT_DIR/build-dirs.log"
echo "$*" >> "$SMITHY_ROOT_DIR/cargo.log"
SH
chmod +x bin/cargo
runner=scripts/parity/run-harnesses.sh
export CARGO_TARGET_DIR="$work/shared-target" CARGO_BUILD_BUILD_DIR="$work/shared-build"
SMITHY_ROOT_DIR="$work" reject language-test-harnesses/rust/run-tests.sh
grep -Fq 'Rust client not staged' failure.log
"$runner" rust-report rust
[[ $(<cargo.log) == $'fmt --check\nclippy --locked --all-targets -- -D warnings\ncheck --locked\ntest --locked' ]]
[[ $(sort -u build-dirs.log | wc -l) == 1 ]]
rm cargo.log

# Keep running Rust after Python rejects missing tests under test/<namespace>/<dialect>.
rm templates/python
mkdir -p templates/python/tests rust-report/python/sql-migration-engine/output
cp -R "$root/templates/python/tests/sql-migration-engine" templates/python/tests/
git add templates/python
echo 0 > rust-report/python/sql-migration-engine/status
reject "$runner" rust-report python rust
grep -q 'Missing generated file: .*_derived_sql.py' failure.log
grep -Fxq 'PASS rust run-tests' failure.log
[[ $(sort -u build-dirs.log | wc -l) == 2 ]]
rm cargo.log

run=rust-report/$key
client=$run/output/src/generated/example/client.rs
for file in rust-report/passed "$run/diff" "$run/status" "$run/output" "$client"; do
  mv "$file" saved
  reject "$runner" rust-report rust
  ln -s "$work/saved" "$file"
  reject "$runner" rust-report rust
  rm "$file"
  mv saved "$file"
done
echo mismatch > "$run/diff"
reject "$runner" rust-report rust
: > "$run/diff"
echo 1 > "$run/status"
reject "$runner" rust-report rust
echo 0 > "$run/status"
git rm -qr --cached templates/rust/tests/*/expected
reject "$runner" rust-report rust
git add templates/rust
: > "$client"
reject "$runner" rust-report rust
[[ ! -e cargo.log ]]
echo 'Comparison reports, Smithy resolution and telemetry variants passed.'
