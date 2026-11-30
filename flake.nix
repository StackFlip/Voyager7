{
  description = "Voyager7 dev shell: stable Rust and Zig 0.17.0 (+ Win7 patches)";

  # Pinned to the same revisions as vendor/ghostty/flake.lock (see flake.lock).
  inputs = {
    nixpkgs.url = "https://releases.nixos.org/nixpkgs/nixpkgs-26.11pre1084552.55ba7f49ef29/nixexprs.tar.zst";
    zig = {
      url = "github:mitchellh/zig-overlay/dcffc7a25ed2cbbc7c1c3c448c312abf46ae6cb8";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, zig, ... }: let
    systems = [ "x86_64-linux" "aarch64-linux" ];
    forAll = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s} s);

    # Zig 0.17.0 with every patch in patches/zig applied, in name order.
    # 0000-* mirrors Ghostty's own flake patch; later ones are Voyager7's Win7 fixes.
    zigPatched = system:
      zig.packages.${system}."0.17.0".overrideAttrs (old: {
        patches = (old.patches or [])
          ++ map (n: ./patches/zig + "/${n}")
            (builtins.filter (n: nixpkgs.lib.hasSuffix ".patch" n)
              (builtins.attrNames (builtins.readDir ./patches/zig)));
      });
  in {
    devShells = forAll (pkgs: system: {
      default = pkgs.mkShell {
        packages = [
          (zigPatched system) pkgs.binutils pkgs.python3 pkgs.git
          pkgs.rustup pkgs.llvmPackages.bintools
          # The documentation site: book.toml, .github/workflows/docs.yml.
          pkgs.mdbook
          pkgs.actionlint # .github/workflows, run by CI
        ];
      };
    });
  };
}
