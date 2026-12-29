#!/usr/bin/env bash
# Render smithy-build.json from templates for example consumer projects.
set -euo pipefail

if (( $# == 0 )) || [[ $1 == all && $# -ne 1 ]]; then
  echo "usage: scripts/render-smithy-build.sh all | <example-dir> [<example-dir> ...]" >&2
  exit 2
fi
if [[ $1 == all ]]; then
  set -- example/{python,python-otel,openapi-reference-python,typescript}
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"

exec python3 - "$@" <<'PY'
import json
import os
import sys
from pathlib import Path

root = Path.cwd()
settings = Path("build/smithy/settings.json")
for arg in sys.argv[1:]:
    project = root / arg
    template = project / "smithy-build.json.template"
    if not project.is_dir():
        sys.exit(f"error: example directory not found: {project}")
    if not template.is_file():
        sys.exit(f"error: missing smithy-build.json.template in {project}")

    config = json.loads(template.read_text().replace("${SMITHY_VERSION}", os.environ["SMITHY_VERSION"]))
    plugins = config["plugins"]
    if "smithplates" in plugins:
        # Keep one copy of the language settings for both parity checks and generation.
        path = project / settings
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(plugins.pop("smithplates"), indent=2) + "\n")
        config.setdefault("imports", []).append(os.path.relpath("rust/traits/models", project))
        binary = os.environ["SMITHPLATES_BIN"]
        if Path(binary) == root / "rust/target/debug/smithplates":
            binary = os.path.relpath(binary, project)
        plugins["run::smithplates"] = {"command": [binary, "--settings", str(settings)]}

    output = project / "smithy-build.json"
    output.write_text(json.dumps(config, indent=2) + "\n")
    print(f"rendered {output}")
PY
