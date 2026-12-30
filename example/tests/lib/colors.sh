# shellcheck shell=bash

reset='' bold='' green='' red='' yellow='' cyan=''
if [[ -t 1 ]]; then
  reset=$'\033[0m'
  bold=$'\033[1m'
  green=$'\033[32m'
  red=$'\033[31m'
  yellow=$'\033[33m'
  cyan=$'\033[36m'
fi

print_pass() { printf '%sPASS%s %s\n' "$green$bold" "$reset" "$*"; }
print_fail() { printf '%sFAIL%s %s\n' "$red$bold" "$reset" "$*" >&2; }
print_info() { printf '%s==>%s %s\n' "$cyan$bold" "$reset" "$*"; }

print_summary() {
  printf '\n%s  passed: %s  failed: %s  skipped: %s\n' \
    "${bold}Summary$reset" "$green$1$reset" "$red$2$reset" "${yellow}0$reset"
}
