#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=run-example-build.sh
source "${ROOT}/scripts/run-example-build.sh"

variant="${SMITHPLATES_OTEL_VARIANT:-default}"
work="${ROOT}/language-test-harnesses/python-otel/target"
case "$variant" in
  default) ;;
  metrics|traces|httpx2) work+="-${variant}" ;;
  *) echo "Unknown telemetry variant: ${variant}" >&2; exit 2 ;;
esac
case "${1:-}" in
  ""|--reuse) ;;
  *) echo "Usage: $0 [--reuse]" >&2; exit 2 ;;
esac
prepare_generator
rm -rf "${work}"
mkdir -p "${work}"
cp -R example/python-otel/{model,smithy-build.json.template} "${work}/"
"${ROOT}/scripts/render-smithy-build.sh" "${work}"
python3 - "$variant" "${work}/build/smithy/settings.json" <<'PY'
import json
import sys
from pathlib import Path

variant = sys.argv[1]
path = Path(sys.argv[2])
config = json.loads(path.read_text())
settings = config["python"]
if variant == "httpx2":
    settings["http"]["client"]["httpLibrary"] = "httpx2"
elif variant in ("metrics", "traces"):
    settings["openTelemetry"].update(metrics=variant == "metrics", traces=variant == "traces")
path.write_text(json.dumps(config, indent=2) + "\n")
PY
run_smithy_build "${work}"
