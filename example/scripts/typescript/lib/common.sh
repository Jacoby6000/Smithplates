#!/usr/bin/env bash
# Shared helpers for TypeScript example validation scripts.
# shellcheck shell=bash

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
EXAMPLE_ROOT="${REPO_ROOT}/example/typescript"
source "${REPO_ROOT}/scripts/lib/typescript.sh"

collect_example_typescript_files() {
  local path
  for path in \
    "${EXAMPLE_ROOT}/src/generated" \
    "${EXAMPLE_ROOT}/tests"; do
    if [[ -d "${path}" ]]; then
      find "${path}" -name '*.ts' -type f
    fi
  done
}
