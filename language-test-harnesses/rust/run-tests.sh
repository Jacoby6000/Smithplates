#!/usr/bin/env bash
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
export CARGO_TARGET_DIR="${root}/target/language-test-harnesses/rust"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
cd "${root}/language-test-harnesses/rust"
if [[ ! -f .staged ]]; then
  echo "error: Rust client not staged; run ./validate --target rust" >&2
  exit 1
fi
cargo check --locked
cargo test --locked
