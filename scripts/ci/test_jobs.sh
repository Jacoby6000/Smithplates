#!/usr/bin/env bash
# Record the commands selected by the real task runner in an empty checkout.
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp --parents rust/.cargo/config.toml rust/rust-toolchain.toml scripts/lib/smithy-version \
  rust/xtask/{Cargo.toml,Cargo.lock,usage.txt,src/*.rs} "$work"
cd "$work/rust"
export CARGO_TARGET_DIR="$work/target"
cargo build --locked --manifest-path xtask/Cargo.toml
cd ..

mkdir bin
cat > record <<'SH'
#!/bin/sh
printf '%s %s [%s]\n' "${0#"$PWD"/}" "$*" "${SMITHPLATES_BIN:-}" >> "$LOG"
SH
chmod +x record
for tool in bin/{bash,cargo,git,python3,uv,cs} scripts/java/smoke.py scripts/docs/check-docs.sh \
  scripts/distribution/{verify-linux,check-fixtures}.sh scripts/parity/project.sh example/tests/run-tests.sh; do
  mkdir -p "${tool%/*}"
  ln -s "$work/record" "$tool"
done

run() {
  PATH="$work/bin" COURSIER=cs SMITHPLATES_BIN='' LOG="$work/$1.log" "$work/target/debug/xtask" ci "${@:2}"
}
run all
for job in workspace templates distribution; do
  run "$job" "$job"
  [[ $(grep -c 'scripts/parity/project.sh' "$job.log") == 1 ]]
done
# Each comparison has a unique report. Java commands may start in either order.
normalize() {
  sed -E 's|rust-parity/run\.[0-9]+|rust-parity/run|g' "$@" | sort
}
normalize workspace.log templates.log distribution.log | diff -u <(normalize all.log) -

debug="$work/rust/target/debug/smithplates"
for script in upgrade.py test_upgrade.py; do
  grep -Fxq "bin/python3 -B scripts/upgrade/$script [$debug]" workspace.log
done
grep -Fq 'bin/cargo test --locked --test embedding -- --ignored' workspace.log
grep -Fq 'bin/cargo test --locked --test cli -- --ignored' workspace.log
grep -Fq -- '--ignored --exact clean_java' workspace.log
grep -Fxq "scripts/java/smoke.py  [$debug]" workspace.log
grep -Fxq "scripts/java/smoke.py --variants [$debug]" workspace.log
grep -Fxq "scripts/docs/check-docs.sh  [$debug]" workspace.log

grep -Fq 'bin/bash scripts/parity/compare.sh --report-dir' templates.log
grep -Fq ' java python typescript rust python-otel ' templates.log
grep -Fq 'scripts/distribution/verify-linux.sh' distribution.log
grep -Fq 'scripts/distribution/check-fixtures.sh' distribution.log
grep -Fxq "bin/bash scripts/run-example-build.sh all [$work/rust/target/dist/smithplates-x86_64-unknown-linux-gnu]" distribution.log
grep -Fq 'example/tests/run-tests.sh typescript python' distribution.log
grep -Fq 'bin/git diff --exit-code HEAD -- example' distribution.log
grep -Fq 'bin/git ls-files --others --exclude-standard -- example' distribution.log
