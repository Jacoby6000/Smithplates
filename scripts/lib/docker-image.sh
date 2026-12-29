# shellcheck shell=bash
# Source with ROOT set to the checkout and set -euo pipefail.
SMITHYSTACHE_TEST_IMAGE="${SMITHYSTACHE_TEST_IMAGE:-smithystache-test:local}"
SMITHYSTACHE_DOCKER_PLATFORM="${SMITHYSTACHE_DOCKER_PLATFORM:-linux/amd64}"

smithystache_docker_image_input_hash() {
  {
    printf '%s\n' "$SMITHYSTACHE_DOCKER_PLATFORM"
    sha256sum Dockerfile .dockerignore flake.nix flake.lock rust/rust-toolchain.toml \
      scripts/lib/docker-image.sh scripts/lib/smithy-version
  } | sha256sum | cut -d ' ' -f1
}

smithystache_docker_image_id() {
  local inputs=$1 image
  image=$(docker image inspect --format \
    '{{.ID}} {{.Os}}/{{.Architecture}}{{if .Variant}}/{{.Variant}}{{end}} {{index .Config.Labels "smithplates.validate.inputs"}}' \
    "$SMITHYSTACHE_TEST_IMAGE") || return 1
  [[ ${image%% *} =~ ^sha256:[0-9a-f]{64}$ && ${image#* } == "$SMITHYSTACHE_DOCKER_PLATFORM $inputs" ]] || return 1
  printf '%s\n' "${image%% *}"
}

smithystache_docker_marker_path_safe() {
  local marker=$1
  [[ ! -L "$ROOT/target" && ! -L "${marker%/*}" && ! -L "$marker" && ( ! -e "$marker" || -f "$marker" ) ]] || {
    echo "error: unsafe Docker input marker path: $marker" >&2
    return 1
  }
}

# Print only the verified ID so a concurrent build cannot redirect docker run.
smithystache_ensure_docker_image() (
  cd "$ROOT" || return 1
  local marker="$ROOT/target/docker-test/image-input.hash" inputs id current pending
  smithystache_docker_marker_path_safe "$marker" || return 1
  inputs=$(smithystache_docker_image_input_hash) || return 1
  if [[ -f "$marker" ]] && id=$(smithystache_docker_image_id "$inputs" 2>/dev/null) &&
      printf '%s\n' "$inputs" "$id" "$SMITHYSTACHE_DOCKER_PLATFORM" | cmp -s - "$marker"; then
    printf '%s\n' "$id"
    return
  fi

  echo "Building Docker test image ($SMITHYSTACHE_TEST_IMAGE)..." >&2
  docker build --platform "$SMITHYSTACHE_DOCKER_PLATFORM" --label "smithplates.validate.inputs=$inputs" \
    -t "$SMITHYSTACHE_TEST_IMAGE" -f Dockerfile . >&2 || return 1
  current=$(smithystache_docker_image_input_hash) || return 1
  if [[ $current != "$inputs" ]]; then
    echo "error: Docker inputs changed during build" >&2
    return 1
  fi
  if ! id=$(smithystache_docker_image_id "$inputs"); then
    echo "error: built Docker image identity, platform or inputs mismatch" >&2
    return 1
  fi
  smithystache_docker_marker_path_safe "$marker" || return 1
  mkdir -p "${marker%/*}" || return 1
  pending=$(mktemp "${marker%/*}/image-input.XXXXXX") || return 1
  trap 'rm -f "$pending"' EXIT
  printf '%s\n' "$inputs" "$id" "$SMITHYSTACHE_DOCKER_PLATFORM" > "$pending" || return 1
  mv -f "$pending" "$marker" || return 1
  printf '%s\n' "$id"
)

# DESNOTE(jbarber, 2026-12-29): Linked worktrees point outside the bind mount.
# Parity checks need HEAD and the index. Include staged blobs from this
# worktree only; the shared Git directory contains other worktrees' data.
smithystache_docker_git_snapshot() (
  local snapshot=$1 head format
  unset GIT_DIR GIT_COMMON_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_OBJECT_DIRECTORY
  cd "$ROOT" || return 1
  head=$(git rev-parse --verify HEAD) || return 1
  format=$(git rev-parse --show-object-format) || return 1
  git -c init.defaultRefFormat=files init -q --object-format="$format" --template= "$snapshot" || return 1
  printf '%s\n' "$head" > "$snapshot/.git/HEAD" || return 1
  cp "$snapshot/.git/HEAD" "$snapshot/.git/shallow" || return 1
  git rev-list --single-worktree --indexed-objects --objects --no-object-names -1 "$head" |
    git pack-objects --stdout | git -C "$snapshot" index-pack --stdin >/dev/null || return 1
  git ls-files --stage -z | git -C "$snapshot" update-index -z --index-info || return 1
  printf 'gitdir: /smithystache-git\n' > "$snapshot/gitfile"
)

# Usage: smithystache_docker_run [docker options] -- command [args...]
smithystache_docker_run() (
  local -a args=()
  while (( $# )) && [[ $1 != -- ]]; do
    args+=("$1")
    shift
  done
  if (( $# < 2 )); then
    echo "error: smithystache_docker_run requires '--' and a command" >&2
    return 2
  fi
  shift
  args+=(-v "$ROOT:/smithystache" -w /smithystache)
  if [[ -L "$ROOT/.git" ]]; then
    echo "error: Docker validation requires a checkout without a .git symlink" >&2
    return 1
  elif [[ -f "$ROOT/.git" ]]; then
    local snapshot
    snapshot=$(mktemp -d) || return 1
    trap 'rm -rf "$snapshot"' EXIT
    smithystache_docker_git_snapshot "$snapshot" || return 1
    args+=(-v "$snapshot/.git:/smithystache-git:ro" -v "$snapshot/gitfile:/smithystache/.git:ro")
  fi

  if [[ -n ${SMITHYSTACHE_DOCKER_CI_CACHE:-} ]]; then
    local cache="$ROOT/.ci-cache" path
    for path in "$cache" "$cache"/{coursier,cargo,cargo/registry,uv}; do
      if [[ -L "$path" ]]; then
        echo "error: unsafe Docker cache mount: $path" >&2
        return 1
      fi
    done
    mkdir -p "$cache"/{coursier,cargo/registry,uv} || return 1
    args+=(-v "$cache/coursier:/root/.cache/coursier"
           -v "$cache/cargo/registry:/root/.cargo/registry" -v "$cache/uv:/root/.cache/uv")
  fi

  local id
  id=$(smithystache_ensure_docker_image) || return 1
  docker run --rm --pull=never --platform "$SMITHYSTACHE_DOCKER_PLATFORM" "${args[@]}" "$id" "$@"
)
