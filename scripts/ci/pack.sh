#!/usr/bin/env bash
set -euo pipefail

version="${1:?usage: pack.sh <version> <directory>}"
out="${2:?usage: pack.sh <version> <directory>}"
goos="${GOOS:-$(go env GOOS)}"
goarch="${GOARCH:-$(go env GOARCH)}"
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
name="vega-$version-$goos-$goarch"
binary=vega
[ "$goos" = windows ] && binary=vega.exe
mkdir "$stage/$name"
(cd "$root/agent" && go build -trimpath -ldflags "-s -w -X main.version=${version#v}" -o "$stage/$name/$binary" ./cmd/vega)
cp "$root/LICENSE" "$stage/$name/"
cp "$root/agent/harness/vega.toml" "$stage/$name/"
if [ "$goos" = windows ]; then
	(cd "$stage" && zip -q -r "$out/$name.zip" "$name")
else
	tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
fi
ls -l "$out"
