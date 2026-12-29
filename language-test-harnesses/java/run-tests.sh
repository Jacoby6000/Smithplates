#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
root=${SMITHY_ROOT_DIR:-$PWD}
# shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
source "$root/scripts/lib/resolve-smithy-build-versions.sh" "$root"
api=$(run_coursier fetch --classpath jakarta.persistence:jakarta.persistence-api:3.2.0)
classes=$(mktemp -d)
trap 'rm -rf "$classes"' EXIT
shopt -s globstar
javac --release 17 -Xlint:all -Werror -cp "$api" -d "$classes" \
  templates/java/tests/sql-entities/expected/src/**/*.java language-test-harnesses/java/Check.java
java -ea -cp "$classes:$api" generated.example.accounts.Check
