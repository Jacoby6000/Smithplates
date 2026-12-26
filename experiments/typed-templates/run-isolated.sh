#!/usr/bin/env bash
# Test harness: expose only the distribution, source templates, cache and system linker.
set -euo pipefail
bundle=$1 home=$2 templates=$3
shift 3
install="/opt/template probe"
mounts=(--ro-bind "$bundle" "$install")
if [[ ${HOST_ONLY:-} = 1 ]]; then
    mounts=(--ro-bind "$bundle/template-probe" "$install/template-probe")
fi
if [[ -d /usr/libexec/gcc ]]; then
    # Recent Ubuntu releases install collect2 and liblto_plugin.so here.
    mounts+=(--ro-bind /usr/libexec/gcc /usr/libexec/gcc)
fi

# Some distributions put extra Rust tools in /usr/lib as well as /usr/bin.
for dir in /usr/lib/{rust*,cargo*}; do
    if [[ -d $dir ]]; then mounts+=(--tmpfs "$dir"); fi
done
exec bwrap --unshare-all --clearenv --proc /proc --dev /dev \
    --ro-bind /usr/lib /usr/lib --symlink usr/lib /lib \
    --ro-bind /lib64/ld-linux-x86-64.so.2 /lib64/ld-linux-x86-64.so.2 \
    --ro-bind /usr/bin/cc /usr/bin/cc \
    "${mounts[@]}" --ro-bind "$templates" "/user templates" \
    --bind "$home" /home/user --chdir /home/user \
    --setenv HOME /home/user --setenv PATH /nonexistent \
    --setenv SERVICE_ID "${SERVICE_ID:-example#Catalog}" \
    -- "$install/template-probe" "$@"
