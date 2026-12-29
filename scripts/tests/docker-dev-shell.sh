#!/usr/bin/env bash
# Optional parity check. Requires host Nix and a local Docker daemon.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
# shellcheck source=scripts/lib/docker-image.sh
source scripts/lib/docker-image.sh

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fingerprint=./scripts/lib/dev-shell-fingerprint.sh
nix develop "$ROOT" --accept-flake-config -c "$fingerprint" | LC_ALL=C sort > "$tmp/host"
smithystache_docker_run -- "$fingerprint" | LC_ALL=C sort > "$tmp/container"
diff -u "$tmp/host" "$tmp/container"
echo "Host and Docker Nix dev shell fingerprints match."
