#!/bin/sh
# Download the latest standalone release and display its command-line help.
set -eu

case "$(uname -s)/$(uname -m)" in
    Linux/x86_64) platform=x86_64-musl ;;
    Linux/aarch64|Linux/arm64) platform=aarch64-musl ;;
    Darwin/arm64) platform=aarch64-macos ;;
    *) echo "Unsupported platform: $(uname -s)/$(uname -m)" >&2; exit 1 ;;
esac

# Restrict both the initial request and redirects to HTTPS.
download() {
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "$@"
}

releases=https://github.com/Terrazzo-Web/Terrazzo/releases
latest=$(download -o /dev/null -w '%{url_effective}' "$releases/latest")
tag=${latest##*/}
version=${tag#v}
case "$version" in
    ''|*[!0-9.]*) echo "Invalid release version: $tag" >&2; exit 1 ;;
esac
archive="terrazzo-terminal-$platform-$version.tar.gz"
directory="$HOME/.terrazzo"
mkdir -p "$directory"
# Stage downloads to avoid leaving a partial archive or replacing the binary on failure.
staging=$(mktemp -d "$directory/.install.XXXXXXXX")
trap 'rm -rf "$staging"' 0
trap 'exit 1' HUP INT TERM
download -o "$staging/$archive" "$releases/download/$tag/$archive"
download -o "$staging/SHA256SUMS" "$releases/download/$tag/SHA256SUMS"
expected=$(awk -v name="$archive" '$2 == name {print $1}' "$staging/SHA256SUMS")
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$staging/$archive")
else
    actual=$(shasum -a 256 "$staging/$archive")
fi
actual=${actual%% *}
if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
    echo "Release checksum mismatch: $archive" >&2
    exit 1
fi
tar -xzf "$staging/$archive" -C "$staging" terrazzo-terminal
mv "$staging/$archive" "$directory/$archive"
mv "$staging/terrazzo-terminal" "$directory/terrazzo-terminal"
"$directory/terrazzo-terminal" --help
printf "\nExecutable installed at: %s\n" "$directory/terrazzo-terminal"
