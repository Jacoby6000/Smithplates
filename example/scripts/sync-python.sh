# shellcheck shell=bash

validate_smithplates_build_output() {
  local build_root=$1
  local generated="${build_root}/src/generated"
  local legacy_path

  if [[ ! -d "${generated}" ]]; then
    echo "error: missing Smithplates generated output at ${generated}" >&2
    exit 1
  fi

  for legacy_path in db http; do
    if [[ -d "${generated}/${legacy_path}" ]]; then
      echo "error: Smithy build emitted legacy template-layout output at src/generated/${legacy_path}/" >&2
      exit 1
    fi
  done

  if [[ -d "${build_root}/tests/db" ]]; then
    echo "error: Smithy build emitted legacy generated tests under tests/db/" >&2
    exit 1
  fi
}

sync_smithplates_output() {
  local example_dir=$1
  local build_root="${example_dir}/build/smithy/source/smithplates"

  if [[ ! -d "${build_root}" ]]; then
    echo "error: missing Smithplates build output at ${build_root}" >&2
    exit 1
  fi

  validate_smithplates_build_output "${build_root}"

  rm -rf "${example_dir}/src/generated"
  cp -a "${build_root}/src/generated" "${example_dir}/src/"

  rm -rf "${example_dir}/tests/petstore" "${example_dir}/tests/db"
  if [[ -d "${build_root}/tests/petstore" ]]; then
    cp -a "${build_root}/tests/petstore" "${example_dir}/tests/"
  fi
  if [[ -f "${build_root}/tests/conftest.py" ]]; then
    cp -a "${build_root}/tests/conftest.py" "${example_dir}/tests/conftest.py"
  fi

  if [[ -d "${build_root}/db" ]]; then
    mkdir -p "${example_dir}/db"
    cp -a "${build_root}/db/." "${example_dir}/db/"
  fi
}
