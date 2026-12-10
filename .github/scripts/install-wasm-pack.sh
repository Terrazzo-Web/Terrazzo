#!/usr/bin/env bash
set -euo pipefail

version=0.15.1
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    target=x86_64-unknown-linux-musl
    checksum=410101009739b9d01c7d5affaaad6e9c9a24b4cba6791a4805db8e89b9bf7af2
    ;;
  Linux-aarch64)
    target=aarch64-unknown-linux-musl
    checksum=7004853c7925ae1984033b5f25866ec604bbc921ef956d5e6c5595bc5af6d30c
    ;;
  Darwin-arm64)
    target=aarch64-apple-darwin
    checksum=bcaf2a418ae39c874b072ea122fec58e11970862cbd8fd4eca2f00a17f76c536
    ;;
  *) echo "Unsupported platform: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac

archive="wasm-pack-v${version}-${target}"
tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT
curl --fail --location --retry 3 \
  "https://github.com/wasm-bindgen/wasm-pack/releases/download/v${version}/${archive}.tar.gz" \
  --output "$tmpdir/$archive.tar.gz"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$tmpdir" && echo "$checksum  $archive.tar.gz" | sha256sum -c -)
else
  (cd "$tmpdir" && echo "$checksum  $archive.tar.gz" | shasum -a 256 -c -)
fi
tar -xzf "$tmpdir/$archive.tar.gz" -C "$tmpdir"
install -d "${CARGO_HOME:-$HOME/.cargo}/bin"
install -m 755 "$tmpdir/$archive/wasm-pack" "${CARGO_HOME:-$HOME/.cargo}/bin/wasm-pack"
"${CARGO_HOME:-$HOME/.cargo}/bin/wasm-pack" --version
