{
  description = "Run small scripts from GitHub and choose what they may do";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "aarch64-linux" "x86_64-linux" ];
      eachSystem = nixpkgs.lib.genAttrs systems;
      forSystem = system:
        let
          pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
          inherit (pkgs) lib stdenv;
          manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
          channel = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain.channel;
          # Static on Linux, so an app built with this command also runs on systems without Nix.
          target = "${stdenv.hostPlatform.parsed.cpu.name}-" +
            (if stdenv.isLinux then "unknown-linux-musl" else "apple-darwin");
          # The window loads the display libraries of the system, which a static program cannot.
          windowTarget = builtins.replaceStrings [ "-musl" ] [ "-gnu" ] target;
          displayLibraries = lib.makeLibraryPath (with pkgs; [
            xorg.libX11 xorg.libXi xorg.libXrandr libxkbcommon fontconfig freetype
          ]);
          toolchain = pkgs.rust-bin.stable.${channel}.minimal.override { targets = [ target ]; };
          platform = pkgs.makeRustPlatform { cargo = toolchain; rustc = toolchain; };
          package = platform.buildRustPackage {
            pname = "besuch";
            version = manifest.package.version;
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml ./Cargo.lock ./rust-toolchain.toml ./build.rs ./src ./window ./tests ./examples
                ./LICENSE ./THIRD_PARTY_LICENSES.txt
              ];
            };
            cargoLock.lockFile = ./Cargo.lock;
            # musl has no fortified versions of the C functions that `ring` calls.
            hardeningDisable = lib.optionals stdenv.isLinux [ "fortify" ];
            nativeBuildInputs = lib.optionals stdenv.isLinux [ pkgs.patchelf ];
            buildPhase = ''
              runHook preBuild
              cargo build --offline --locked --release --target ${windowTarget} --package besuch-window
              cargo build --offline --locked --release --target ${target} --bin besuch-runner
              cp target/${target}/release/besuch-runner runner
              RUNNER="$PWD/runner" cargo build --offline --locked --release --target ${target} --bin besuch
              runHook postBuild
            '';
            # The complete tests run in CI. Here the installed command builds and runs an app.
            doCheck = false;
            installPhase = ''
              runHook preInstall
              install -Dm755 target/${target}/release/besuch "$out/bin/besuch"
              install -Dm755 target/${windowTarget}/release/besuch-window "$out/bin/besuch-window"
              install -Dm644 -t "$out/share/licenses/besuch" LICENSE THIRD_PARTY_LICENSES.txt
              runHook postInstall
            '';
            # After the phase that removes search paths nothing links against.
            postFixup = lib.optionalString stdenv.isLinux ''
              patchelf --add-rpath "${displayLibraries}" "$out/bin/besuch-window"
            '';
            doInstallCheck = true;
            installCheckPhase = ''
              runHook preInstallCheck
              "$out/bin/besuch" --version
              "$out/bin/besuch" build -o "$TMPDIR/report" examples/report.mr
              "$TMPDIR/report" LICENSE
              "$out/bin/besuch-window" ask </dev/null
              runHook postInstallCheck
            '';
            meta = {
              description = manifest.package.description;
              homepage = manifest.package.homepage;
              license = lib.licenses.mit;
              mainProgram = "besuch";
              platforms = systems;
            };
          };
        in { inherit pkgs package toolchain; };
    in {
      packages = eachSystem (system: { default = (forSystem system).package; });
      apps = eachSystem (system: {
        default = { type = "app"; program = "${self.packages.${system}.default}/bin/besuch"; };
      });
      checks = eachSystem (system: { package = self.packages.${system}.default; });
      devShells = eachSystem (system:
        let env = forSystem system;
        in { default = env.pkgs.mkShell { packages = [ env.toolchain env.pkgs.gitMinimal ]; }; });
    };
}
