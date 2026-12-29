# syntax=docker/dockerfile:1

FROM nixos/nix:2.24.7

RUN mkdir -p /etc/nix && \
    echo "experimental-features = nix-command flakes" >> /etc/nix/nix.conf && \
    echo "filter-syscalls = false" >> /etc/nix/nix.conf && \
    git config --global --add safe.directory /smithystache

# Keep the verified flake outside the runtime mount. Nix can then enter the
# warmed shell without counting revisions in a shallow worktree snapshot.
WORKDIR /smithystache-shell
COPY flake.nix flake.lock ./
COPY rust/rust-toolchain.toml rust/
COPY scripts/lib/smithy-version scripts/lib/

# Python wheels such as Ruff expect the system ELF loader on amd64 and arm64.
RUN nix develop --accept-flake-config -c bash -euc '\
    loader=$(cat "$NIX_CC/nix-support/dynamic-linker"); \
    mkdir -p /lib /lib64; \
    ln -s "$loader" /lib/; \
    ln -s "$loader" /lib64/; \
    cd rust; \
    rustup toolchain install --no-self-update'

WORKDIR /smithystache
ENTRYPOINT ["nix", "develop", "path:/smithystache-shell", "--accept-flake-config", "-c"]
CMD ["./validate"]
