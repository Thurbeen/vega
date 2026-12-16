#!/usr/bin/env bash
set -euo pipefail

version="${1:?usage: install-fleet.sh <thurbox version> <directory>}"
dest="${2:?usage: install-fleet.sh <thurbox version> <directory>}"
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) asset="thurbox-v$version-x86_64-unknown-linux-musl.tar.gz" ;;
Linux-aarch64) asset="thurbox-v$version-aarch64-unknown-linux-musl.tar.gz" ;;
Darwin-arm64) asset="thurbox-v$version-aarch64-apple-darwin.tar.gz" ;;
MINGW*-x86_64 | MSYS*-x86_64) asset="thurbox-v$version-x86_64-pc-windows-msvc.zip" ;;
*)
	echo "no Fleet build for $(uname -s)-$(uname -m)" >&2
	exit 2
	;;
esac
base="https://github.com/Thurbeen/thurbox/releases/download/v$version"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/$asset" "$base/$asset"
curl -fsSL --retry 3 -o "$work/sums" "$base/thurbox-$version-sha256sums.txt"
want=$(awk -v name="$asset" '{ file = $2; sub(/^\*/, "", file) } file == name { print $1 }' "$work/sums")
if command -v sha256sum >/dev/null; then
	have=$(sha256sum "$work/$asset" | cut -d' ' -f1)
else
	have=$(shasum -a 256 "$work/$asset" | cut -d' ' -f1)
fi
if [ -z "$want" ] || [ "$want" != "$have" ]; then
	echo "checksum of $asset does not match the release's list" >&2
	exit 1
fi
mkdir -p "$dest"
case "$asset" in
*.zip)
	mkdir -p "$work/out"
	if command -v unzip >/dev/null; then
		unzip -q -o "$work/$asset" -d "$work/out"
	else
		7z x -y -o"$work/out" "$work/$asset" >/dev/null
	fi
	;;
*) mkdir -p "$work/out" && tar -xzf "$work/$asset" -C "$work/out" ;;
esac
find "$work/out" -type f \( -name 'fleet' -o -name 'fleet.exe' -o -name 'runtime-mux' -o -name 'runtime-mux.exe' -o -name 'workspace-git' -o -name 'workspace-git.exe' \) -exec cp {} "$dest/" \;
chmod +x "$dest"/* 2>/dev/null || true
"$dest/fleet" version --json >/dev/null
echo "Fleet $version in $dest"
