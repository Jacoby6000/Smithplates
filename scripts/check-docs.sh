#!/usr/bin/env bash
# Use the checkout's debug CLI unless the caller selects another build.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 scripts/sync_reusable_components.py --check
python3 scripts/check-doc-links.py
python3 scripts/rust-java/tutorials.py
