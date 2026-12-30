# shellcheck shell=bash

resolve_target() {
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
}

select_cases() {
  local LC_ALL=C file name had_dotglob=0
  local -A requested=()
  for name in "$@"; do
    requested["$name.case.json"]=1
  done

  CASE_NAMES=()
  shopt -q dotglob && had_dotglob=1
  shopt -s dotglob
  for file in "$TESTS_ROOT"/cases/*.case.json; do
    name=${file##*/}
    if (( $# )) && [[ -z ${requested[$name]:-} ]]; then
      continue
    fi
    [[ -f $file && ! -L $file ]] || continue
    CASE_NAMES+=("${name%.case.json}")
  done
  (( had_dotglob )) || shopt -u dotglob
  (( ${#CASE_NAMES[@]} ))
}
