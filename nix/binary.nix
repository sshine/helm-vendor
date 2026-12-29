# Prebuilt release binaries, for consumers who want helm-vendor without a Rust
# toolchain entering their build closure.
#
# The pinned version deliberately trails Cargo.toml: it names the last tag whose
# artifacts are published, not whatever the working tree happens to claim. Bump
# `release` here once a tag's Release workflow has finished.
#
# The hashes are the ones the release publishes alongside each tarball, so they
# can be checked against the .sha256 assets rather than taken on faith.
{ ... }:
{
  perSystem =
    {
      system,
      pkgs,
      lib,
      ...
    }:
    let
      release = {
        version = "0.7.0";
        hashes = {
          "x86_64-linux" = "sha256-A1/fvaV/bWTQPN4QjvPMbY2EOz4T8Am8N9SFDDS7PGM=";
          "aarch64-linux" = "sha256-yJbo+mgPlQg/YaOVM2dc3mqQrCv8LjOPpjlFRUirF/I=";
        };
      };

      triple = {
        "x86_64-linux" = "x86_64-unknown-linux-musl";
        "aarch64-linux" = "aarch64-unknown-linux-musl";
      };

      tag = "v${release.version}";

      tarball = pkgs.fetchurl {
        url = "https://github.com/sshine/helm-vendor/releases/download/${tag}/helm-vendor-${tag}-${triple.${system}}.tar.gz";
        hash = release.hashes.${system};
      };
    in
    lib.optionalAttrs (release.hashes ? ${system}) {
      packages.helm-vendor-bin =
        pkgs.runCommand "helm-vendor-bin-${release.version}"
          {
            nativeBuildInputs = [ pkgs.makeWrapper ];

            meta = {
              description = "CLI for vendoring Helm charts from a charts.toml registry (prebuilt)";
              mainProgram = "helm-vendor";
              license = with lib.licenses; [
                mit
                asl20
              ];
              platforms = lib.attrNames release.hashes;
              sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
            };
          }
          ''
            tar -xzf ${tarball}
            install -Dm755 helm-vendor $out/bin/helm-vendor

            wrapProgram $out/bin/helm-vendor \
              --prefix PATH : ${
                lib.makeBinPath [
                  pkgs.kubernetes-helm
                  pkgs.diffutils
                  pkgs.git
                ]
              }
          '';
    };
}
