#!/usr/bin/env bash
# Render smithy-build.json from templates for example consumer projects.
#
# Usage:
#   scripts/render-smithy-build.sh all
#   scripts/render-smithy-build.sh example/python [example/openapi-reference-python ...]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

# shellcheck source=lib/resolve-smithy-build-versions.sh
source "${ROOT}/scripts/lib/resolve-smithy-build-versions.sh" "${ROOT}"

usage() {
  cat <<'EOF' >&2
usage: scripts/render-smithy-build.sh all
       scripts/render-smithy-build.sh <example-dir> [<example-dir> ...]
EOF
  exit 2
}

render_example() {
  local example_dir=$1
  if [[ ! -d "${example_dir}" ]]; then
    echo "error: example directory not found: ${example_dir}" >&2
    exit 1
  fi

  local template="${example_dir}/smithy-build.json.template"
  local output="${example_dir}/smithy-build.json"
  if [[ ! -f "${template}" ]]; then
    echo "error: missing smithy-build.json.template in ${example_dir}" >&2
    exit 1
  fi

  python3 - "${template}" "${output}" <<'PY'
import json
import os
from pathlib import Path
import sys

template, output = map(Path, sys.argv[1:])
config = json.loads(template.read_text().replace("${SMITHY_VERSION}", os.environ["SMITHY_VERSION"]))
plugins = config["plugins"]
if "smithplates" in plugins:
    # Keep one copy of the language settings for both parity checks and generation.
    settings = Path("build/smithy/settings.json")
    path = output.parent / settings
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(plugins.pop("smithplates"), indent=2) + "\n")
    config.setdefault("imports", []).append(os.path.relpath("rust/traits/models", output.parent))
    binary = os.environ["SMITHPLATES_BIN"]
    if Path(binary) == Path.cwd() / "rust/target/debug/smithplates":
        binary = os.path.relpath(binary, output.parent)
    plugins["run::smithplates"] = {
        "command": [binary, "--settings", str(settings)]
    }
output.write_text(json.dumps(config, indent=2) + "\n")
PY
  echo "rendered ${output}"
}

if [[ $# -eq 0 ]]; then
  usage
fi

if [[ "$1" == "all" ]]; then
  if [[ $# -ne 1 ]]; then
    usage
  fi
  render_example "${ROOT}/example/python"
  render_example "${ROOT}/example/python-otel"
  render_example "${ROOT}/example/openapi-reference-python"
  render_example "${ROOT}/example/typescript"
else
  for example_dir in "$@"; do
    if [[ "${example_dir}" != /* ]]; then
      example_dir="${ROOT}/${example_dir}"
    fi
    render_example "${example_dir}"
  done
fi
