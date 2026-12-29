#!/usr/bin/env bash
# Shared helpers for Python example validation scripts.
# shellcheck shell=bash

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
EXAMPLE_ROOT="${REPO_ROOT}/example/python"

ensure_example_env() {
  cd "${EXAMPLE_ROOT}" || return 1
  uv sync || return 1
  export PYTHONPATH="${EXAMPLE_ROOT}/src"
  export PYTHONDONTWRITEBYTECODE=1
  export MYPYPATH="${EXAMPLE_ROOT}/tests/petstore/db/postgres/stubs:${EXAMPLE_ROOT}/src"
}
