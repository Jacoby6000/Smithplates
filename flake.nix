{
  description = "Smithplates development and test environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    flake-utils.url = "github:numtide/flake-utils";
  };

  nixConfig = {
    extra-experimental-features = "nix-command flakes";
  };

  outputs = { self, nixpkgs, flake-utils, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          config.allowUnfree = false;
        };

        # Match the compatibility projections in scripts/parity.
        jdk = pkgs.jdk17_headless;
        cs = pkgs.coursier.override { jre = jdk; };
        coursier = pkgs.writeShellScriptBin "coursier" ''
          exec ${cs}/bin/cs "$@"
        '';

        smithyVersion = pkgs.lib.removeSuffix "\n" (builtins.readFile ./scripts/lib/smithy-version);
        smithy = pkgs.writeShellScriptBin "smithy" ''
          set -euo pipefail
          classpath=$(${cs}/bin/cs fetch --classpath software.amazon.smithy:smithy-cli:${smithyVersion})
          exec ${jdk}/bin/java -cp "$classpath" software.amazon.smithy.cli.SmithyCli "$@"
        '';

        runner = name: pkgs.writeShellScriptBin name ''
          set -euo pipefail
          root=$(${pkgs.git}/bin/git rev-parse --show-toplevel)
          cd "$root"
          if [[ $# -gt 1 ]]; then echo "usage: ${name} [target]" >&2; exit 2; fi
          export SMITHYSTACHE_VALIDATE_BACKEND=nix
          target="''${1:-all}"
          # The Nix apps have always left Petstore files intact.
          if [[ ''${target,,} == all ]]; then target=core; fi
          exec ./validate ${if name == "run-linters" then "lint" else "test"} --target "$target"
        '';
        runners = pkgs.lib.genAttrs [ "run-linters" "run-tests" ] runner;
      in {
        devShells.default = pkgs.mkShell {
          packages = [
            # rustup selects each workspace's rust-toolchain.toml.
            pkgs.rustup
            pkgs.cmake
            jdk
            coursier
            smithy
            pkgs.jq
            pkgs.uv
            pkgs.python3
            pkgs.nodejs_22
            pkgs.docker-client
            pkgs.git
            pkgs.pre-commit
          ];

          JAVA_HOME = jdk.home;

          shellHook = ''
            if [[ $- == *i* ]]; then
              echo "  ./validate                     # lint and test"
              echo "  ./validate --target generator  # Rust workspace"
              echo "  ./validate --target templates  # fixture parity and runtime tests"
            fi
          '';
        };

        packages = runners;
        apps = builtins.mapAttrs (name: script: {
          type = "app";
          program = "${script}/bin/${name}";
          meta.description = "Run ${name} through ./validate in the Smithplates development shell";
        }) runners;
      });
}
