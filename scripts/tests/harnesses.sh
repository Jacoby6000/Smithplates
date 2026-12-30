#!/usr/bin/env bash
# Exercise the real scheduler, report staging and pytest arguments with local tools.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
git init -q
mkdir -p bin report results cargo-home
cp -R "$root/scripts" .
runner=scripts/parity/run-harnesses.sh
export PATH="$work/bin:$PATH"
export CARGO_HOME="$work/cargo-home"
export SMITHPLATES_BIN=/bin/false
unset SMITHPLATES_CLIENT_CACHE SMITHPLATES_CLIENT_MATCH
cat > bin/docker <<'SH'
#!/bin/sh
touch "$SMITHY_ROOT_DIR/results/docker"
exit 1
SH
chmod +x bin/docker

cat > task <<'SH'
#!/usr/bin/env bash
set -euo pipefail
suite=$(basename "$(dirname "$0")")
task=$(basename "$0" .sh)
results="$SMITHY_ROOT_DIR/results"
[[ $(git rev-parse --show-toplevel) == "$PWD" && $PWD != "$SMITHY_ROOT_DIR" ]]
[[ $TMPDIR == "$TMP" && $TEMP == "$TMP" && -d $TMPDIR && $UV_LOCKED == 1 ]]
[[ -z ${UV_PROJECT_ENVIRONMENT-}${MYPY_CACHE_DIR-}${RUFF_CACHE_DIR-}${PYTEST_ADDOPTS-} ]]
[[ -z ${SMITHPLATES_TEST_POSTGRES_DSN-}${SMITHYSTACHE_PYTHON_IMPL-}${SMITHYSTACHE_PYTHON_SERVICE_TYPE-} ]]
if [[ $suite != python-otel ]]; then
  [[ $(< "templates/$suite/tests/demo/expected/input") == "fresh $suite" ]]
fi
if [[ $suite == rust && $MODE == overlap ]]; then
  [[ -f language-test-harnesses/rust/.staged && -s $SMITHPLATES_CLIENT_CACHE/work ]]
fi
if [[ $suite == python* ]]; then
  [[ -f language-test-harnesses/python/uv.lock ]]
  if [[ ! -e project ]]; then
    mkdir language-test-harnesses/python/.venv
    touch project
    if [[ $MODE == overlap ]]; then
      echo "$PWD" > "$results/$suite"
      # The first two jobs must both start before either can finish.
      for ((i=0; i<500; i++)); do
        [[ -s $results/python && -s $results/python-otel ]] && break
        sleep .02
      done
      [[ -s $results/python && -s $results/python-otel ]]
    fi
  fi
elif [[ $MODE == overlap ]]; then
  [[ -e $results/python.done || -e $results/python-otel.done ]]
fi
echo "$suite $task" >> "$results/tasks"
echo "private $suite $task"
if [[ $task == run-linters ]]; then
  echo "$TMPDIR" > linted
  if [[ $MODE == failures && $suite == python ]]; then exit 3; fi
  case "$MODE" in
    signal) kill -TERM "$$" ;;
    shell-status) exit 130 ;;
    orphan-TERM)
      trap 'touch "$results/leader.stopped"; exit 0' TERM
      (
        trap '' TERM
        echo "$BASHPID" > "$results/descendant"
        exec sleep 30
      ) &
      for ((i=0; i<500; i++)); do
        [[ -s $results/descendant ]] && break
        sleep .02
      done
      [[ -s $results/descendant ]]
      kill -TERM "$PPID"
      wait
      ;;
    interrupt-INT|interrupt-TERM)
      trap 'touch "$results/$suite.stopped"; exit 0' INT TERM
      if [[ $suite == typescript ]]; then
        touch "$results/typescript.ready"
      elif [[ $suite == python ]]; then
        for ((i=0; i<500; i++)); do
          [[ -f $results/typescript.ready ]] && break
          sleep .02
        done
        [[ -f $results/typescript.ready ]]
        kill "-${MODE#interrupt-}" "$PPID"
      fi
      sleep 12
      exit 1
      ;;
  esac
else
  if [[ $suite != java && $suite != python-otel ]]; then
    [[ $(< linted) == "$TMPDIR" ]]
  fi
  touch "$results/$suite.done"
  if [[ $MODE == failures && $suite == typescript ]]; then
    echo 'no tests collected' >&2
    exit 5
  fi
fi
SH
chmod +x task
for suite in python python-otel java typescript rust; do
  dest=language-test-harnesses/$suite
  mkdir -p "$dest"
  cp task "$dest/run-tests.sh"
  if [[ $suite != java && $suite != python-otel ]]; then cp task "$dest/run-linters.sh"; fi
  if [[ $suite == python-otel ]]; then continue; fi
  mkdir -p "templates/$suite/tests/demo/"{smithy,expected} "report/$suite/demo/output"
  echo tracked > "templates/$suite/tests/demo/expected/input"
  echo "fresh $suite" > "report/$suite/demo/output/input"
  echo 0 > "report/$suite/demo/status"
  touch "report/$suite/demo/diff"
done
touch report/passed language-test-harnesses/python/uv.lock
# Exercise the cache hook during staging with stub toolchain version probes.
cp "$root"/language-test-harnesses/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml} language-test-harnesses/rust/
for tool in rustc cargo cc; do ln -s "$(type -P true)" "bin/$tool"; done
git add templates language-test-harnesses

export MODE=overlap SMITHPLATES_HARNESS_JOBS=2
SMITHPLATES_CLIENT_CACHE="$work/cache" UV_PROJECT_ENVIRONMENT=shared MYPY_CACHE_DIR=shared \
  RUFF_CACHE_DIR=shared PYTEST_ADDOPTS=--collect-only \
  SMITHPLATES_TEST_POSTGRES_DSN=external SMITHYSTACHE_PYTHON_IMPL=sqlite SMITHYSTACHE_PYTHON_SERVICE_TYPE=db \
  "$runner" report python python-otel java typescript rust > output
[[ $(< results/python) != "$(< results/python-otel)" ]]
[[ $(wc -l < results/tasks) == 8 ]]
grep -Fxq 'private python run-tests' "$(< results/python)/logs/python-run-tests.log"
grep -Fxq 'Rust client: cold build' output
grep -q '^Rust client cache staging: ' output

export MODE=serial
: > results/tasks
SMITHPLATES_HARNESS_JOBS=1 "$runner" report python java python-otel
[[ $(< results/tasks) == $'python run-linters\npython run-tests\njava run-tests\npython-otel run-tests' ]]

for mode in signal shell-status; do
  : > results/tasks
  status=0
  MODE=$mode SMITHPLATES_HARNESS_JOBS=1 "$runner" report python java rust > output 2>&1 || status=$?
  if [[ $mode == signal ]]; then [[ $status == 143 ]]; else [[ $status == 130 ]]; fi
  grep -q 'FAIL python run-linters:' output
  [[ $(< results/tasks) == 'python run-linters' ]]
  if grep -q '^==> java' output; then exit 1; fi
done
for signal in INT TERM; do
  : > results/tasks
  status=0
  MODE=interrupt-$signal "$runner" report python typescript java rust > output 2>&1 || status=$?
  if [[ $signal == INT ]]; then [[ $status == 130 ]]; else [[ $status == 143 ]]; fi
  [[ -f results/python.stopped && -f results/typescript.stopped ]]
  [[ $(sort results/tasks) == $'python run-linters\ntypescript run-linters' ]]
  [[ $(grep -c '^Harness: ' output) == 2 ]]
  grep -Fxq "Harness run interrupted by SIG$signal" output
  rm results/{python.stopped,typescript.stopped,typescript.ready}
done
: > results/tasks
status=0
MODE=orphan-TERM SMITHPLATES_HARNESS_JOBS=1 "$runner" report python java > output 2>&1 || status=$?
[[ $status == 143 ]]
[[ -f results/leader.stopped ]]
[[ $(< results/tasks) == 'python run-linters' ]]
grep -Fxq 'private python run-linters' output
grep -Fxq 'Harness run interrupted by SIGTERM' output
# Orphans may remain as zombies until the host's init reaps them.
descendant=$(< results/descendant)
for ((i=0; i<50; i++)); do
  state=$(ps -o stat= -p "$descendant" || true)
  [[ -z $state || $state == Z* ]] && break
  sleep .02
done
if [[ -n $state && $state != Z* ]]; then
  kill -KILL "$descendant"
  echo 'Interrupted harness left a live descendant' >&2
  exit 1
fi
echo 'PASS interrupted tasks stop active groups and skip tests and pending suites'

# Block inside the real cache helper, with a tool that needs the kill deadline.
rm bin/rustc
cat > bin/rustc <<'SH'
#!/usr/bin/env bash
set -eu
[[ $* == '-vV' ]]
trap '' INT TERM
stage=$(ps -o ppid= -p "$PPID")
printf '%s %s %s\n' "$$" "$PPID" "$stage" > "$SMITHY_ROOT_DIR/results/staging.ready"
exec sleep 30
SH
chmod +x bin/rustc
for signal in INT TERM; do (
  rm -f results/staging.ready
  : > results/tasks
  SMITHPLATES_CLIENT_CACHE="$work/interrupted-cache" SMITHPLATES_HARNESS_JOBS=1 \
    "$runner" report rust java > output 2>&1 &
  runner_pid=$!
  staging_pids=()
  trap 'kill -KILL "$runner_pid" ${staging_pids[@]+"${staging_pids[@]}"} 2>/dev/null || true
        wait "$runner_pid" 2>/dev/null || true' EXIT
  for ((i=0; i<250; i++)); do
    [[ -s results/staging.ready ]] && break
    sleep .02
  done
  read -r -a staging_pids < results/staging.ready
  kill "-$signal" "$runner_pid"
  for ((i=0; i<250; i++)); do
    kill -0 "$runner_pid" 2>/dev/null || break
    sleep .02
  done
  if kill -0 "$runner_pid" 2>/dev/null; then
    echo "SIG$signal left the runner waiting on staging" >&2
    exit 1
  fi
  status=0
  wait "$runner_pid" || status=$?
  if [[ $signal == INT ]]; then [[ $status == 130 ]]; else [[ $status == 143 ]]; fi
  grep -q '^FAIL rust stage:' output
  grep -Fxq "Harness run interrupted by SIG$signal" output
  [[ $(grep -c '^Harness: ' output) == 1 && ! -s results/tasks ]]
  for pid in "${staging_pids[@]}"; do
    state=$(ps -o stat= -p "$pid" || true)
    if [[ -n $state && $state != Z* ]]; then
      echo "SIG$signal left staging process $pid running" >&2
      exit 1
    fi
  done
  trap - EXIT
); done
echo 'PASS interrupted staging stops cache tools and skips pending work'

export MODE=failures
rmdir templates/java/tests/demo/smithy
status=0
"$runner" report python typescript java rust > output 2>&1 || status=$?
[[ $status == 1 ]]
grep -q 'FAIL python run-linters:' output
grep -Fxq 'PASS python run-tests' output
grep -q 'FAIL typescript run-tests:' output
grep -Fxq 'no tests collected' output
grep -q 'FAIL java stage:' output
grep -Fxq 'No fixtures for java' output
grep -Fxq 'PASS rust run-tests' output

: > results/tasks
status=0
LC_ALL=C GIT_CONFIG_COUNT=invalid "$runner" report rust > output 2>&1 || status=$?
[[ $status == 1 && ! -s results/tasks ]]
grep -q '^FAIL rust stage:' output
grep -q '^error: .*GIT_CONFIG_COUNT' output

for jobs in '' 0 -1 3 many; do
  if SMITHPLATES_HARNESS_JOBS=$jobs "$runner" report rust > output 2>&1; then exit 1; fi
  grep -q SMITHPLATES_HARNESS_JOBS output
done
for suite in rust bogus; do
  if "$runner" report rust "$suite" > output 2>&1; then exit 1; fi
done
[[ ! -s results/tasks && ! -e results/docker ]]

cp -R "$root"/language-test-harnesses/python/{lib,run-tests.sh} language-test-harnesses/python/
cat > bin/uv <<'SH'
#!/usr/bin/env bash
set -eu
if [[ $1 == sync ]]; then exit 0; fi
[[ $1 == run && $2 == pytest && $5 == --basetemp=* && -d ${5#*=} ]]
echo "${5#*=}" >> "$RESULTS"
[[ ${!#} != fail ]]
SH
chmod +x bin/uv
export RESULTS="$work/results/basetemp"
language-test-harnesses/python/run-tests.sh pass &
first=$!
if language-test-harnesses/python/run-tests.sh fail; then exit 1; fi
wait "$first"
[[ $(sort -u "$RESULTS" | wc -l) == 2 ]]
while IFS= read -r path; do [[ ! -e $path ]]; done < "$RESULTS"
echo 'PASS isolated language suites, failure reporting and pytest scratch directories'
