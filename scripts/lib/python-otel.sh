# shellcheck shell=bash

otel_target() {
  case "$1" in
    default) echo target ;;
    metrics|traces|httpx2) echo "target-$1" ;;
    *) echo "Unknown telemetry variant: $1" >&2; return 2 ;;
  esac
}

otel_build_config() {
  python3 - "$1/example/python-otel/smithy-build.json.template" "$2" <<'PY'
import json
import sys
from pathlib import Path

template, variant = sys.argv[1:]
config = json.loads(Path(template).read_text())
settings = config["plugins"]["smithplates"]["python"]
if variant == "httpx2":
    settings["http"]["client"]["httpLibrary"] = "httpx2"
elif variant in ("metrics", "traces"):
    settings["openTelemetry"].update(metrics=variant == "metrics", traces=variant == "traces")
print(json.dumps(config, indent=2))
PY
}
