#!/usr/bin/env bash
set -euo pipefail

usage="usage: add-macos-to-release.sh <version> <directory of the archive>"
version="${1:?$usage}"
dir="${2:?$usage}"
missing=$(cat "$(dirname "$0")/macos-files-missing.md")
cd "$dir"
archive="vega-$version-aarch64-apple-darwin.tar.gz"
sums="vega-$version-sha256sums.txt"
gh release upload "$version" "$archive" --clobber
gh release download "$version" --pattern "$sums" --output released-sums --clobber
sum=(sha256sum)
command -v sha256sum >/dev/null || sum=(shasum -a 256)
{
	grep -v "  $archive\$" released-sums
	"${sum[@]}" "$archive"
} >"$sums"
gh release upload "$version" "$sums" --clobber
gh release view "$version" --json body --jq .body | grep -vxF "$missing" >notes || true
gh release edit "$version" --notes-file notes
