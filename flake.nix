{
  description = "blood-entropy: entropy experiments with public blood smear images and simulated speckle";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    # NIST SP 800-90B entropy assessment tool (source only, built below)
    sp800-90b = {
      url = "github:usnistgov/SP800-90B_EntropyAssessment";
      flake = false;
    };

    # BCCD blood smear dataset (MIT license), read-only from the store
    bccd = {
      url = "github:Shenggan/BCCD_Dataset";
      flake = false;
    };
  };

  outputs = { self, nixpkgs, sp800-90b, bccd }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      perSystem = pkgs:
      let
        inherit (pkgs) lib stdenv;

        # ea_non_iid needs the 64-bit variant (divsufsort64.h / -ldivsufsort64)
        libdivsufsort64 = pkgs.libdivsufsort.overrideAttrs (old: {
          cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DBUILD_DIVSUFSORT64=ON" ];
        });

        ea-non-iid = stdenv.mkDerivation {
          pname = "sp800-90b-ea-non-iid";
          version = "unstable-${sp800-90b.shortRev or "dirty"}";
          src = sp800-90b;
          sourceRoot = "source/cpp";

          buildInputs = [ pkgs.bzip2 libdivsufsort64 pkgs.jsoncpp pkgs.openssl ]
            # Apple clang has no OpenMP of its own
            ++ lib.optionals stdenv.cc.isClang [ pkgs.llvmPackages.openmp ];

          # The upstream Makefile hardcodes Linux paths and -march=native.
          # Include and library paths come from buildInputs via the cc wrapper.
          buildPhase = ''
            runHook preBuild
            make non_iid \
              ARCH=generic \
              CXX=c++ \
              CXXFLAGS="-std=c++11 -O2 -fopenmp ${lib.optionalString (!stdenv.cc.isClang) "-ffloat-store"}"
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            install -Dm755 ea_non_iid $out/bin/ea_non_iid
            runHook postInstall
          '';

          meta = {
            description = "NIST SP 800-90B non-IID entropy estimators";
            homepage = "https://github.com/usnistgov/SP800-90B_EntropyAssessment";
            mainProgram = "ea_non_iid";
          };
        };
      in
      {
        packages = {
          inherit ea-non-iid;
          default = ea-non-iid;
        };

        devShell = pkgs.mkShell {
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            pkgs.rust-analyzer
            (pkgs.python3.withPackages (ps: [ ps.matplotlib ]))
            ea-non-iid
          ];

          EA_NON_IID = lib.getExe ea-non-iid;
          BCCD_DATASET = "${bccd}";

          shellHook = ''
            echo "blood-entropy: ea_non_iid and the BCCD dataset are ready"
            echo "run: scripts/run_all.sh"
          '';
        };
      };
    in
    {
      packages = forAllSystems (pkgs: (perSystem pkgs).packages);
      devShells = forAllSystems (pkgs: { default = (perSystem pkgs).devShell; });
    };
}
