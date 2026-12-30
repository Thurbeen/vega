#!/usr/bin/env bash
set -euo pipefail

usage="usage: checksums.sh <version> <directory of the archives>"
version="${1:?$usage}"
dir="${2:?$usage}"
cd "$dir"
sums="vega-v${version#v}-sha256sums.txt"
files=(vega-*)
[ ! -e VEGA.exe ] || files+=(VEGA.exe)
sha256sum "${files[@]}" >"$sums"
cat "$sums"
