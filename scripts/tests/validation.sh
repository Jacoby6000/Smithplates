#!/usr/bin/env bash
# Exercise the harness entry points with tiny fixtures and stubbed tools.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git init -q "$work"
python=language-test-harnesses/python
typescript=language-test-harnesses/typescript
cp --parents "$python"/{run-*.sh,lib/common.sh} "$typescript"/run-*.sh \
  example/scripts/python/{run-linters.sh,lib/common.sh} example/scripts/typescript/run-*.sh \
  scripts/lib/typescript.sh validate rust/.cargo/config.toml rust/rust-toolchain.toml \
  scripts/lib/smithy-version rust/xtask/{Cargo.toml,Cargo.lock,usage.txt,src/*.rs} "$work"
cd "$work"
mkdir bin
export PATH="$work/bin:$PATH"
unset SMITHYSTACHE_PYTHON_SERVICE_TYPE SMITHYSTACHE_PYTHON_IMPL FAIL_STAGE FAIL_SIGNAL

expect_failure() {
  local message=$1
  shift
  if "$@" >output 2>&1 || ! grep -Fq "$message" output; then
    cat output >&2
    echo "Expected '$message' and a nonzero exit from: $*" >&2
    exit 1
  fi
}

cat >bin/uv <<'EOF'
#!/usr/bin/env bash
case ${2:-} in
  ruff) printf '%s\n' "$@" >>"ruff.$3" ;;
  mypy) echo "$PYTHONPATH" >>mypy.paths ;;
esac
if [[ $* == "run ${FAIL_STAGE:-none} "* && $* == *"/$FAIL_CASE"* ]]; then
  echo "failed: $FAIL_STAGE" >&2
  if [[ -n ${FAIL_SIGNAL:-} ]]; then kill "-$FAIL_SIGNAL" "$$"; fi
  exit 1
fi
EOF
chmod +x bin/uv
sql=templates/python/tests/sql-demo/expected
http=templates/python/tests/http-demo
mkdir -p "$sql/src/generated/demo" "$sql/test/demo"/{sqlite,postgres} "$http/expected/src"
touch "$sql/src/generated/demo/shared model.py"
touch "$sql/test/demo"/{sqlite,postgres}/test_demo_derived_sql.py
touch "$http/expected/src/demo.py" "$http/test_demo.py"
echo expected/src/demo.py >"$http/mypy-files.txt"

"$python/run-linters.sh"
printf '%s\n' "$work/$sql/src" "$work/$sql/src" "$work/$http/expected/src" | diff -u - "$python/mypy.paths"
find "$work/templates" -name '*.py' | sort >python-files
for stage in check format; do
  [[ $(grep -cx ruff "$python/ruff.$stage") == 1 ]]
  grep '\.py$' "$python/ruff.$stage" | sort | diff -u python-files -
done
export REAL_FIND
REAL_FIND=$(command -v find)
cat >bin/find <<'EOF'
#!/usr/bin/env bash
if [[ /$1/ == *"/$FAIL_CASE/"* ]]; then
  echo partial.py
  echo "partial discovery: $FAIL_CASE" >&2
  exit 1
fi
exec "$REAL_FIND" "$@"
EOF
chmod +x bin/find
for suite in http-demo sql-demo; do
  expect_failure "partial discovery: $suite" env FAIL_CASE="$suite" "$python/run-linters.sh"
done
expect_failure 'partial discovery: sql-demo' env FAIL_CASE=sql-demo "$python/run-tests.sh"
mkdir -p example/python/src/{server,generated/petstore}
expect_failure 'partial discovery: src/server' env FAIL_CASE=src/server example/scripts/python/run-linters.sh
rm bin/find
# An empty formatting list would let Ruff check the entire working directory.
touch example/python/src/generated/petstore/pet.py
expect_failure 'no Python files found' example/scripts/python/run-linters.sh
for suite in http-demo sql-demo; do
  expect_failure 'failed: pytest' env FAIL_CASE="$suite" FAIL_STAGE=pytest "$python/run-tests.sh"
  for stage in 'ruff check' 'ruff format' mypy; do
    expect_failure "failed: $stage" env FAIL_CASE="$suite" FAIL_STAGE="$stage" "$python/run-linters.sh"
  done
done
cp -R "${sql%/expected}" templates/python/tests/sql-next
cp -R "$http" templates/python/tests/http-next
for task in run-tests run-linters; do
  if [[ $task == run-tests ]]; then stage=pytest; else stage=mypy; fi
  for suite in sql http; do
    # Keep walking cases for ordinary failures, but stop on signals from the same tool.
    status=0
    SMITHYSTACHE_PYTHON_IMPL=sqlite FAIL_CASE="$suite-demo" FAIL_STAGE=$stage \
      "$python/$task.sh" >output 2>&1 || status=$?
    [[ $status == 1 ]]
    grep -Eq "^==> (pytest )?$suite-next / " output
    for signal in INT TERM; do
      status=0
      SMITHYSTACHE_PYTHON_IMPL=sqlite FAIL_CASE="$suite-demo" FAIL_STAGE=$stage FAIL_SIGNAL=$signal \
        "$python/$task.sh" >output 2>&1 || status=$?
      if [[ $signal == INT ]]; then [[ $status == 130 ]]; else [[ $status == 143 ]]; fi
      grep -Fxq "failed: $stage" output
      if grep -Eq "^==> (pytest )?$suite-next / " output; then exit 1; fi
    done
  done
done
rm -r templates/python/tests/{sql-next,http-next}
SMITHYSTACHE_PYTHON_SERVICE_TYPE=demo "$python/run-tests.sh"
expect_failure 'unknown Python impl filter: typo' env SMITHYSTACHE_PYTHON_IMPL=typo "$python/run-tests.sh"
expect_failure 'no Python SQL' env SMITHYSTACHE_PYTHON_SERVICE_TYPE=missing "$python/run-tests.sh"

rm "$http/expected/src/demo.py"
expect_failure 'no Python files to lint' "$python/run-linters.sh"
touch "$http/expected/src/demo.py"
: >"$http/mypy-files.txt"
expect_failure 'no mypy files' "$python/run-linters.sh"
echo expected/src/demo.py >"$http/mypy-files.txt"
rm "$http/test_demo.py"
expect_failure 'no Python HTTP tests' "$python/run-tests.sh"
rm "$http/mypy-files.txt"
expect_failure 'no Python HTTP cases' "$python/run-linters.sh"
expect_failure 'no Python HTTP cases' env SMITHYSTACHE_PYTHON_SERVICE_TYPE=demo "$python/run-linters.sh"
export SMITHYSTACHE_PYTHON_SERVICE_TYPE=db
"$python/run-tests.sh"
SMITHYSTACHE_PYTHON_IMPL=postgres "$python/run-tests.sh"
mv "${sql%/expected}" linked-case
ln -s "$work/linked-case" "${sql%/expected}"
touch linked-case/test_migrations.py
expect_failure 'failed: mypy' env FAIL_CASE=test_migrations.py FAIL_STAGE=mypy "$python/run-linters.sh"
mkdir -p "$sql/src/generated/demo/postgres"
touch "$sql/src/generated/demo/postgres/unsupported.md"
expect_failure 'no Python SQL variants for postgres' "$python/run-tests.sh"
rm "$sql/src/generated/demo/postgres/unsupported.md"

# The demo namespace in sql-demo must not enable another fixture's orphaned tests.
orphan=templates/python/tests/sql-other/expected/test/demo/postgres
mkdir -p "$orphan"
touch "$orphan/test_other_derived_sql.py"
rm "$sql/test/demo/postgres/test_demo_derived_sql.py"
SMITHYSTACHE_PYTHON_IMPL=sqlite "$python/run-tests.sh"
expect_failure 'no Python SQL variants for postgres' env SMITHYSTACHE_PYTHON_IMPL=postgres "$python/run-tests.sh"
expect_failure 'no Python SQL variants for postgres' env SMITHYSTACHE_PYTHON_SERVICE_TYPE=demo "$python/run-tests.sh"
expect_failure 'no Python SQL' "$python/run-linters.sh"
mv "$sql/src/generated/demo" "$sql/src/generated/space name"
mv "$sql/test/demo" "$sql/test/space name"
SMITHYSTACHE_PYTHON_IMPL=sqlite "$python/run-tests.sh"
rm -r "$sql/src"
expect_failure 'no Python namespaces' "$python/run-tests.sh"
echo 'PASS Python filters, required suites and lint failures'

modules=example/typescript/node_modules
fixture=templates/typescript/tests/http-demo
mkdir -p "$modules"/{axios,.bin} "$fixture"
printf '#!/usr/bin/env bash\nexit 0\n' >bin/pass
chmod +x bin/pass
cp bin/pass bin/npm
cp bin/pass "$modules/.bin/tsc"
cp bin/pass "$modules/.bin/tsx"
expect_failure 'no TypeScript' "$typescript/run-linters.sh"
expect_failure 'no TypeScript' "$typescript/run-tests.sh"
touch "$fixture/tsconfig.json"
"$typescript/run-linters.sh"
expect_failure 'no TypeScript tests' "$typescript/run-tests.sh"
touch "$fixture/demo.test.ts"
"$typescript/run-tests.sh"
example=example/scripts/typescript/run-tests.sh
expect_failure 'no TypeScript files' "$example"
mkdir -p example/typescript/{src/generated,tests}
touch example/typescript/src/generated/demo.ts
expect_failure 'tests/*.test.ts' "$example"
touch example/typescript/tests/demo.test.ts
"$example"
printf '#!/bin/sh\necho "compiler failed" >&2\nexit 1\n' >"$modules/.bin/tsc"
expect_failure 'compiler failed' "$example"
echo 'PASS TypeScript fixture and test discovery'

for project in python typescript; do
  mkdir -p "example/scripts/$project"
  cp bin/pass "example/scripts/$project/run-linters.sh"
done
cp bin/pass scripts/run-example-build.sh
export SMITHPLATES_BIN="$work/bin/pass" CARGO_TARGET_DIR="$work/target"
unset SMITHYSTACHE_VALIDATE_BACKEND
cd rust
cargo xtask examples lint all
for project in python typescript; do
  runner="../example/scripts/$project/run-linters.sh"
  rm "$runner"
  expect_failure "example/scripts/$project/run-linters.sh" cargo xtask examples lint all
  cp ../bin/pass "$runner"
done
printf '#!/usr/bin/env bash\nexit 42\n' >../language-test-harnesses/typescript/run-linters.sh
status=0
../validate lint --target typescript || status=$?
[[ $status == 42 ]]
[[ $(cargo xtask socket test --target python) == required ]]
[[ $(cargo xtask socket test --target python/db/sqlite) == none ]]
[[ $(cargo xtask socket --dry-run) == none ]]
echo 'PASS required example linters, nested exit status and socket selection'

# The tracked migration tests invoke the checkout CLI after changing directories.
mkdir -p ../scripts/parity target/debug
cp ../bin/pass ../bin/cargo
cp ../bin/pass ../scripts/parity/project.sh
cp ../bin/pass ../scripts/parity/compare.sh
cp ../bin/pass target/debug/smithplates
cat >../language-test-harnesses/python/run-tests.sh <<'EOF'
#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
[[ $SMITHYSTACHE_PYTHON_IMPL == sqlite ]]
[[ $SMITHPLATES_BIN -ef ../../rust/target/debug/smithplates ]]
"$SMITHPLATES_BIN" --version
EOF
"$CARGO_TARGET_DIR/debug/xtask" validate test --target python/db/sqlite
echo 'PASS checkout CLI in the tracked SQL harness'
