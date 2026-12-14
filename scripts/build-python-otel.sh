#!/usr/bin/env bash
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
source "${ROOT}/scripts/run-example-build.sh"
require_java
require_sbtn
require_coursier

variant="${SMITHPLATES_OTEL_VARIANT:-default}"
work="${ROOT}/language-test-harnesses/python-otel/target"
case "$variant" in
  default) ;;
  metrics|traces|httpx2) work+="-${variant}" ;;
  *) echo "Unknown telemetry variant: ${variant}" >&2; exit 2 ;;
esac
case "${1:-}" in
  "") sbtn publishM2 ;;
  --reuse) ;;
  *) echo "Usage: $0 [--reuse]" >&2; exit 2 ;;
esac
rm -rf "${work}"
mkdir -p "${work}"
cp -R example/python-otel/{model,smithy-build.json.template} "${work}/"
source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"
cd "${work}"
python3 - "$variant" <<'PY'
import json
import os
import sys
from pathlib import Path
from string import Template

variant = sys.argv[1]
template = Template(Path("smithy-build.json.template").read_text())
config = json.loads(template.substitute(os.environ))
settings = config["plugins"]["smithplates"]["python"]
if variant == "httpx2":
    settings["http"]["client"]["httpLibrary"] = "httpx2"
elif variant in ("metrics", "traces"):
    settings["openTelemetry"].update(metrics=variant == "metrics", traces=variant == "traces")
Path("smithy-build.json").write_text(json.dumps(config, indent=2))
PY
run_smithy_build_with_local_plugin
