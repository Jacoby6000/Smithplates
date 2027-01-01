#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

run=(uv run --no-project --with jsonschema==4.26.0)
"${run[@]}" scripts/distribution/test_manifest.py
"${run[@]}" scripts/distribution/test_model_packages.py
"${run[@]}" scripts/distribution/test_provider_packages.py
exec "${run[@]}" scripts/distribution/package.py --verify --manifest
