#!/usr/bin/env bash
# Print a stable fingerprint of the flake dev shell for host/container parity checks.
#
# Keep this in sync with devShells.default. Host and image use different Nix releases.
set -euo pipefail
cd "$(dirname "$0")/../.."

for cmd in nix rustup cargo rustc rustfmt cargo-clippy cmake java javac coursier smithy jq \
           uv python3 node npm docker git pre-commit; do
  if ! command -v "$cmd" >/dev/null; then
    echo "Missing dev shell command: $cmd" >&2
    exit 1
  fi
  printf '%s=present\n' "$cmd"
done

for workspace in rust language-test-harnesses/rust; do
  (
    cd "$workspace"
    for cmd in rustc cargo rustfmt cargo-clippy; do
      "$cmd" --version | sed "s|^|$workspace/$cmd-version=|"
    done
  )
done

java --version | sed -n '1s/^/java-version=/p'
coursier version | sed 's/^/coursier-version=/'
for cmd in smithy jq uv python3 node npm docker; do
  "$cmd" --version | sed "s/^/$cmd-version=/"
done
