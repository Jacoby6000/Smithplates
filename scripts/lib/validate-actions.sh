# shellcheck shell=bash

smithystache_validate_build_generator() {
  # The parity scripts and examples share this binary even with a custom Cargo target dir.
  (cd rust && cargo build --locked --bin smithplates --target-dir target)
  export SMITHPLATES_BIN="$PWD/rust/target/debug/smithplates"
}

smithystache_validate_run_actions() {
  if (( $# == 0 )); then
    echo "error: no validate actions to run" >&2
    return 2
  fi

  local target action project
  target=$(smithystache_validate_normalize_target "${SMITHYSTACHE_VALIDATE_TARGET:-all}")
  export SMITHYSTACHE_VALIDATE_TARGET="$target"
  for action in "$@"; do
    case "$action" in
      lint|test) ;;
      *) echo "error: unknown validate action: $action" >&2; return 2 ;;
    esac
  done

  local examples_built=0
  for action in "$@"; do
    case "$target" in
      all|plugin)
        if [[ $action == lint ]]; then
          ./scripts/run-linters.sh plugin
        else
          ./scripts/run-tests.sh plugin
        fi
        ;;
    esac
    case "$target" in
      all|templates|python|python/db|python/db/*|typescript|rust)
        if [[ $action == test ]]; then
          ./scripts/run-tests.sh templates
        elif [[ " $* " != *" test "* || $target == python/db* ]]; then
          # Full language harnesses already lint the freshly generated tree.
          ./scripts/run-linters.sh templates
        fi
        ;;
    esac
    case "$target" in
      all|examples|examples/*)
        project=all
        if [[ $target == examples/* ]]; then project=${target#examples/}; fi
        if (( ! examples_built )); then
          smithystache_validate_build_generator
          ./scripts/run-example-build.sh "$project"
          if [[ $project == python && " $* " == *" test "* ]]; then
            # The Python HTTP tests also exercise the OpenAPI reference client.
            ./scripts/run-example-build.sh openapi-reference-python
          fi
          examples_built=1
        fi
        if [[ $action == lint ]]; then
          ./scripts/run-example-linters.sh "$project"
        else
          SMITHYSTACHE_EXAMPLE_BUILD_DONE=1 ./scripts/run-example-tests.sh "$project"
        fi
        ;;
    esac
  done
}
