#!/usr/bin/env bash
# The comparator formats and checks files outside the generator's sandbox.
set -euo pipefail

if [[ ${1:-} == --settings ]]; then
  [[ $# == 4 && $3 == --output ]]
  args=()
  while read -r lib; do
    args+=(--ro-bind "$lib" "$lib")
  done < "$INSTALL/libs"
  exec bwrap --unshare-all --clearenv --dev /dev --proc /proc "${args[@]}" \
    --ro-bind "$INSTALL/cli" /opt/smithplates \
    --ro-bind "$2" /project/settings.json \
    --ro-bind "$INSTALL/external" /project/rust/generator/templates/external \
    --bind "$4" /output --chdir /project --setenv PATH /nonexistent \
    -- /opt/smithplates/bin/smithplates --settings settings.json --output /output
fi

cd "$(dirname "$0")/../.."
dist=$PWD/rust/target/dist
archives=("$dist"/smithplates-*-x86_64-unknown-linux-gnu.tar.gz)
if [[ $# != 1 && ( ${#archives[@]} != 1 || ! -f ${archives[0]} ) ]]; then
  echo "Pass a trusted Linux archive or first run python3 scripts/distribution/package.py --verify" >&2
  exit 2
fi
archive=$(realpath "${1:-${archives[0]}}")
sha256sum "$archive" | sed "s,  .*/,  ," | diff -u "$archive.sha256" -
INSTALL=$(mktemp -d "$dist/fixtures.XXXXXXXX")
export INSTALL
trap 'rm -rf "$INSTALL"' EXIT
mkdir "$INSTALL/cli"
tar -xzf "$archive" --strip-components=1 -C "$INSTALL/cli"
ldd "$INSTALL/cli/bin/smithplates" | awk '$2 == "=>" {print $3} $1 ~ /^\// {print $1}' > "$INSTALL/libs"
cp -R rust/generator/templates/external "$INSTALL/"
SMITHPLATES_BIN="$PWD/scripts/distribution/check-fixtures.sh" scripts/parity/compare.sh
