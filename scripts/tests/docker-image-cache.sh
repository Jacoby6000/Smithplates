#!/usr/bin/env bash
# Run the real image and mount helpers with fake Docker and Nix commands.
set -euo pipefail
source_root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ROOT="$tmp/main checkout"
mkdir -p "$ROOT"/{rust,scripts/lib,scripts/tests} "$tmp/bin"
cd "$ROOT"
cp "$source_root"/{Dockerfile,.dockerignore,flake.nix,flake.lock,validate} .
cp "$source_root/rust/rust-toolchain.toml" rust/
cp "$source_root/scripts/lib/smithy-version" scripts/lib/
cp "$source_root"/scripts/lib/{docker-image,dev-shell-fingerprint}.sh scripts/lib/
cp "$source_root/scripts/tests/docker-dev-shell.sh" scripts/tests/
unset -f docker nix
unset GIT_DIR GIT_COMMON_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY SMITHYSTACHE_DOCKER_CI_CACHE
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git init -q
git add .
git -c user.name=Test -c user.email=test@example.org commit -qm initial

export PATH="$tmp/bin:$PATH" FAKE="$tmp"
export SMITHYSTACHE_TEST_IMAGE=test:custom SMITHYSTACHE_DOCKER_PLATFORM=linux/amd64
FAKE_ID="sha256:$(printf '%064d' 1)"
export FAKE_ID
cat > "$tmp/bin/docker" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  image)
    [[ $2 == inspect && $3 == --format && $5 == "$SMITHYSTACHE_TEST_IMAGE" ]]
    [[ $4 == '{{.ID}} '*'.Variant'*'smithplates.validate.inputs'* ]]
    cat "$FAKE/image"
    ;;
  build)
    [[ $2 == --platform && $3 == "$SMITHYSTACHE_DOCKER_PLATFORM" && $4 == --label ]]
    [[ $5 =~ ^smithplates\.validate\.inputs=[0-9a-f]{64}$ ]]
    [[ $6 == -t && $7 == "$SMITHYSTACHE_TEST_IMAGE" && $8 == -f && $9 == Dockerfile && ${10} == . ]]
    touch "$FAKE/built"
    echo "$FAKE_ID $3 ${5#*=}" > "$FAKE/image"
    case ${fault:-} in
      failed) exit 1 ;;
      retagged) printf 'sha256:%064d %s other-inputs\n' 2 "$3" > "$FAKE/image" ;;
      platform) echo "$FAKE_ID linux/arm64 ${5#*=}" > "$FAKE/image" ;;
      malformed) echo "bad $3 ${5#*=}" > "$FAKE/image" ;;
      changed) echo changed >> flake.lock ;;
    esac
    ;;
  run)
    printf '%s\n' "$@" > "$FAKE/run"
    if [[ ${fault:-} == run ]]; then exit 23; fi
    for arg in "$@"; do
      case "$arg" in
        *:/smithystache-git:ro)
          repo=${arg%:/smithystache-git:ro}
          git --git-dir="$repo" fsck --no-dangling
          if git --git-dir="$repo" cat-file -e "$SIBLING_BLOB"; then exit 1; fi
          git --git-dir="$repo" rev-parse HEAD > "$FAKE/head"
          git --git-dir="$repo" ls-files --stage -z > "$FAKE/index"
          ;;
        *:/smithystache/.git:ro) cat "${arg%:/smithystache/.git:ro}" > "$FAKE/gitfile" ;;
      esac
    done
    if [[ $* == *'cargo xtask socket '* ]]; then
      echo "${FAKE_SOCKET:-required}"
    elif [[ ${!#} == ./scripts/lib/dev-shell-fingerprint.sh ]]; then
      printf 'cargo\n%s\n' "${fault:-rustc}"
    fi
    ;;
  *) echo "Unexpected Docker command: $*" >&2; exit 1 ;;
esac
FAKE
cat > "$tmp/bin/nix" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == develop && $2 == "$PWD" && $3 == --accept-flake-config && $4 == -c && $5 == ./scripts/lib/dev-shell-fingerprint.sh ]]
printf 'rustc\ncargo\n'
FAKE
chmod +x "$tmp/bin/"*
# shellcheck source=scripts/lib/docker-image.sh
source scripts/lib/docker-image.sh
marker=target/docker-test/image-input.hash

rebuild() {
  rm -f "$tmp/built"
  smithystache_ensure_docker_image > "$tmp/result" 2> "$tmp/log" || { cat "$tmp/log" >&2; exit 1; }
  [[ -f "$tmp/built" && $(<"$tmp/result") == "$FAKE_ID" && -f $marker ]]
}
rebuild
rm "$tmp/built"
smithystache_docker_run -- ./validate test "two words"
[[ ! -e "$tmp/built" && ! -e .ci-cache ]]
run=(run --rm --pull=never --platform linux/amd64)
printf '%s\n' "${run[@]}" -v "$ROOT:/smithystache" -w /smithystache "$FAKE_ID" ./validate test "two words" | cmp - "$tmp/run"
if fault=run smithystache_docker_run -- ./validate; then exit 1; else [[ $? == 23 ]]; fi
echo "PASS verified reuse and command forwarding by immutable ID"

unset SMITHPLATES_HARNESS_JOBS
for jobs in default serial; do
  opts=(-v /var/run/docker.sock:/var/run/docker.sock)
  if [[ $jobs == serial ]]; then
    export SMITHPLATES_HARNESS_JOBS=1
    opts+=(-e SMITHPLATES_HARNESS_JOBS=1)
  fi
  SMITHYSTACHE_VALIDATE_BACKEND=docker ./validate test --target templates
  printf '%s\n' "${run[@]}" "${opts[@]}" -v "$ROOT:/smithystache" -w /smithystache \
    "$FAKE_ID" env SMITHYSTACHE_VALIDATE_BACKEND=local ./validate test --target templates | cmp - "$tmp/run"
done
unset SMITHPLATES_HARNESS_JOBS
FAKE_SOCKET=none SMITHPLATES_HARNESS_JOBS=1 SMITHYSTACHE_VALIDATE_BACKEND=docker ./validate test --target rust
printf '%s\n' "${run[@]}" -e SMITHPLATES_HARNESS_JOBS=1 -v "$ROOT:/smithystache" -w /smithystache \
  "$FAKE_ID" env SMITHYSTACHE_VALIDATE_BACKEND=local ./validate test --target rust | cmp - "$tmp/run"
echo "PASS Docker validation preserves default and serial harness selection"

for input in Dockerfile .dockerignore flake.nix flake.lock rust/rust-toolchain.toml scripts/lib/{docker-image.sh,smithy-version}; do
  echo '# changed' >> "$input"
  rebuild
done
SMITHYSTACHE_DOCKER_PLATFORM=linux/arm64/v8 rebuild
rebuild
rm "$tmp/image"
rebuild
read -r inputs < "$marker"
printf 'sha256:%064d linux/amd64 %s\n' 2 "$inputs" > "$tmp/image"
rebuild
echo "$FAKE_ID linux/arm64 $inputs" > "$tmp/image"
rebuild
printf '\0' >> "$marker"
rebuild
echo "\$(touch executed)" > "$marker"
rebuild
[[ ! -e executed ]]
echo "PASS changed inputs, missing or replaced image, platform and invalid markers rebuild"

rm "$marker" "$tmp/run"
for fault in failed retagged platform malformed changed; do
  if fault="$fault" smithystache_docker_run -- true 2> "$tmp/log"; then exit 1; fi
  [[ ! -e $marker && ! -e "$tmp/run" ]]
done
unset fault
rebuild
for path in "$marker" target/docker-test target; do
  mv "$path" "$tmp/original"
  ln -s "$tmp/original" "$path"
  if smithystache_docker_run -- true 2> "$tmp/log"; then exit 1; fi
  rm "$path"
  mv "$tmp/original" "$path"
done
echo "PASS rejected builds and symlinked markers cannot authorize a run"

cache="$ROOT/.ci-cache"
opts=(-e EXAMPLE=1 -v /var/run/docker.sock:/var/run/docker.sock)
SMITHYSTACHE_DOCKER_CI_CACHE=1 smithystache_docker_run "${opts[@]}" -- ./validate
printf '%s\n' "${run[@]}" "${opts[@]}" -v "$ROOT:/smithystache" -w /smithystache \
  -v "$cache/coursier:/root/.cache/coursier" -v "$cache/cargo/registry:/root/.cargo/registry" \
  -v "$cache/uv:/root/.cache/uv" "$FAKE_ID" ./validate | cmp - "$tmp/run"
rmdir "$cache/uv"
ln -s "$tmp" "$cache/uv"
if SMITHYSTACHE_DOCKER_CI_CACHE=1 smithystache_docker_run -- true 2> "$tmp/log"; then exit 1; fi
echo "PASS opt-in socket and dependency mounts"

ROOT="$tmp/linked checkout"
git worktree add -q --detach "$ROOT"
echo private > sibling
git add sibling
SIBLING_BLOB=$(git rev-parse :sibling)
export SIBLING_BLOB
cd "$ROOT"
git -c user.name=Test -c user.email=test@example.org commit -q --allow-empty -m linked
echo tracked > staged
touch untracked
git add staged
GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=init.defaultObjectFormat GIT_CONFIG_VALUE_0=sha256 \
  GIT_CONFIG_KEY_1=init.defaultRefFormat GIT_CONFIG_VALUE_1=reftable GIT_DEFAULT_REF_FORMAT=reftable \
  bash scripts/tests/docker-dev-shell.sh
snapshot=$(sed -n 's|/\.git:/smithystache-git:ro$||p' "$tmp/run")
[[ -n "$snapshot" && ! -e "$snapshot" && $(<"$tmp/gitfile") == 'gitdir: /smithystache-git' ]]
git rev-parse HEAD | cmp - "$tmp/head"
git ls-files --stage -z | cmp - "$tmp/index"
printf '%s\n' "${run[@]}" -v "$ROOT:/smithystache" -w /smithystache \
  -v "$snapshot/.git:/smithystache-git:ro" -v "$snapshot/gitfile:/smithystache/.git:ro" \
  "$FAKE_ID" ./scripts/lib/dev-shell-fingerprint.sh | cmp - "$tmp/run"
if fault=mismatch bash scripts/tests/docker-dev-shell.sh > "$tmp/log"; then exit 1; fi
echo "PASS linked worktree isolation and dev shell fingerprint mismatch detection"
