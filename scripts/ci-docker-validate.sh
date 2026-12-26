#!/usr/bin/env bash
# CI smoke checks for the Docker validate path:
#   1. flake dev shell inside the test image matches the host nix develop shell
#      (see scripts/lib/dev-shell-fingerprint.sh and CONTRIBUTING.md)
#   2. ./validate uses local tools by default and honors the Docker override
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

echo "==> Docker image cache protocol regressions (fake Docker)"
bash ./scripts/tests/docker-image-cache.sh

# shellcheck source=scripts/lib/docker-image.sh
source "${ROOT}/scripts/lib/docker-image.sh"
# shellcheck source=scripts/lib/validate-backend.sh
source "${ROOT}/scripts/lib/validate-backend.sh"

tmpdir="$(mktemp -d)"
trap 'rm -rf "${tmpdir}"' EXIT

host_fp="${tmpdir}/host.txt"
container_fp="${tmpdir}/container.txt"

echo "==> fingerprint host nix develop shell"
nix develop "${ROOT}" --accept-flake-config -c "${ROOT}/scripts/lib/dev-shell-fingerprint.sh" \
  | LC_ALL=C sort > "${host_fp}"

smithystache_ensure_docker_image

echo "==> fingerprint container nix develop shell"
smithystache_docker_run -- ./scripts/lib/dev-shell-fingerprint.sh \
  | LC_ALL=C sort > "${container_fp}"

if ! diff -u "${host_fp}" "${container_fp}"; then
  echo "error: dev shell fingerprint mismatch between host nix and Docker nix" >&2
  exit 1
fi
echo "==> dev shell fingerprints match"

echo "==> check local default and Docker override"
unset SMITHYSTACHE_VALIDATE_BACKEND
[[ $(smithystache_validate_detect_backend) == local ]]
[[ $(SMITHYSTACHE_VALIDATE_BACKEND=docker smithystache_validate_detect_backend) == docker ]]
