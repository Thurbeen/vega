#!/usr/bin/env bash
set -euo pipefail

usage="usage: pack.sh <version> <target> <directory of the built binary> <output directory>"
version="${1:?$usage}"
target="${2:?$usage}"
built="${3:?$usage}"
out="${4:?$usage}"
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
name="vega-$version-$target"
binary=vega
case "$target" in
*windows*) binary=vega.exe ;;
esac
mkdir "$stage/$name"
cp "$built/$binary" "$stage/$name/"
[ ! -d "$built/VEGA.app" ] || cp -R "$built/VEGA.app" "$stage/$name/"
cp "$root/LICENSE" "$stage/$name/"
cp "$root/crates/vega/harness/vega.toml" "$stage/$name/"
git -C "$root" ls-files -z install.sh install.ps1 crates/vega/harness tasks workspace |
	tar -C "$root" --null -T - -cf - | tar -C "$stage/$name" -xf -
sum=(sha256sum)
command -v sha256sum >/dev/null || sum=(shasum -a 256)
(cd "$stage/$name" && find . -type f -exec "${sum[@]}" {} + | sort -k 2 >"$stage/release.sums")
mv "$stage/release.sums" "$stage/$name/"
case "$target" in
*windows*)
	if command -v zip >/dev/null; then
		(cd "$stage" && zip -q -r "$out/$name.zip" "$name")
	else
		(cd "$stage" && 7z a -bso0 "$out/$name.zip" "$name")
	fi
	;;
*) tar -C "$stage" -czf "$out/$name.tar.gz" "$name" ;;
esac
ls -l "$out"
