#!/usr/bin/env bash
set -euo pipefail

usage="usage: check-archive.sh <version> <target> <directory of the archive>"
version="${1:?$usage}"
target="${2:?$usage}"
out="${3:?$usage}"
unpacked=$(mktemp -d)
trap 'rm -rf "$unpacked"' EXIT
name="vega-$version-$target"
binary=vega
app=
case "$target" in
*windows*)
	binary=vega.exe
	7z x -bso0 "-o$unpacked" "$out/$name.zip"
	;;
*) tar -C "$unpacked" -xzf "$out/$name.tar.gz" ;;
esac
case "$target" in
*apple*)
	app="VEGA.app "
	codesign --verify --strict "$unpacked/$name/VEGA.app"
	;;
esac
says=$("$unpacked/$name/$binary" version | tr -d '\r')
if [ "$says" != "vega ${version#v}" ]; then
	printf 'the packed vega says "%s", not "vega %s"\n' "$says" "${version#v}" >&2
	exit 1
fi
holds=$(ls "$unpacked/$name" | LC_ALL=C sort | tr '\n' ' ')
wanted="LICENSE ${app}crates install.ps1 install.sh release.sums tasks $binary vega.toml workspace "
if [ "$holds" != "$wanted" ]; then
	printf 'the archive holds "%s", not "%s"\n' "$holds" "$wanted" >&2
	exit 1
fi
