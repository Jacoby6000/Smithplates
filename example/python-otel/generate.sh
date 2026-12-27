#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
exec scripts/run-example-build.sh python-otel
