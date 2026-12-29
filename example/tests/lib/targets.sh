# shellcheck shell=bash

resolve_target() (
  local name=$1 role=$2 script=$3 dir="$TESTS_ROOT/targets/$1"
  if ! cd -P "$dir" 2>/dev/null; then
    echo "error: unknown language target '$name' (missing $dir)" >&2
    return 1
  fi
  if [[ ! -f $script || ! -x $script ]]; then
    echo "error: $role target '$name' must provide executable $script" >&2
    return 1
  fi
  printf '%s\n' "$PWD/$script"
)

filter_case_names() {
  local LC_ALL=C file name filter
  shopt -s dotglob
  for file in "$TESTS_ROOT"/cases/*.case.json; do
    [[ -f $file && ! -L $file ]] || continue
    name=${file##*/}
    name=${name%.case.json}
    if (( $# == 0 )); then
      printf '%s\n' "$name"
      continue
    fi
    for filter in "$@"; do
      if [[ $name == "$filter" ]]; then
        printf '%s\n' "$name"
        break
      fi
    done
  done
}
