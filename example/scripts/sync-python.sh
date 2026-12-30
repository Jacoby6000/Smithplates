# shellcheck shell=bash

sync_smithplates_output() {
  local dir=${1:?example directory required} language=${2:-python}
  local build=$dir/build/smithy/source/smithplates
  local generated=$build/src/generated tests=$build/tests legacy

  [[ $language == python || $language == typescript ]] || return 2
  if [[ $language == python && ! -d $build ]]; then
    echo "error: missing Smithplates build output at $build" >&2
    return 1
  elif [[ ! -d $generated ]]; then
    echo "error: missing Smithplates generated output at $generated" >&2
    return 1
  fi

  if [[ $language == python ]]; then
    for legacy in db http; do
      if [[ -d $generated/$legacy ]]; then
        echo "error: Smithy build emitted legacy template-layout output at src/generated/$legacy/" >&2
        return 1
      fi
    done
    if [[ -d $tests/db ]]; then
      echo "error: Smithy build emitted legacy generated tests under tests/db/" >&2
      return 1
    fi
  fi

  rm -rf -- "$dir/src/generated" || return
  cp -a -- "$generated" "$dir/src/" || return

  if [[ $language == typescript ]]; then
    [[ -d $tests ]] || return 0
    rm -rf -- "$dir/tests/generated" || return
    cp -a -- "$tests" "$dir/tests/generated"
    return
  fi

  rm -rf -- "$dir/tests/petstore" "$dir/tests/db" || return
  if [[ -d $tests/petstore ]]; then
    cp -a -- "$tests/petstore" "$dir/tests/" || return
  fi
  if [[ -f $tests/conftest.py ]]; then
    cp -a -- "$tests/conftest.py" "$dir/tests/conftest.py" || return
  fi
  if [[ -d $build/db ]]; then
    mkdir -p -- "$dir/db" || return
    cp -a -- "$build/db/." "$dir/db/"
  fi
}
