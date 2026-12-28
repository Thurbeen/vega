#!/bin/sh
set -eu
cd "$(dirname "$0")"

missing=
need() { missing="$missing${missing:+ }$1"; }

if command -v apt-get >/dev/null 2>&1; then
	install="sudo apt-get install" compiler=build-essential config=pkg-config webview=libwebkit2gtk-4.1-dev
elif command -v pacman >/dev/null 2>&1; then
	install="sudo pacman -S" compiler=gcc config=pkgconf webview=webkit2gtk-4.1
else
	install="install with your package manager:" compiler="a C compiler" config=pkg-config webview="the development files of webkit2gtk-4.1"
fi
command -v cc >/dev/null 2>&1 || need "$compiler"
if ! command -v pkg-config >/dev/null 2>&1; then
	need "$config"
	need "$webview"
elif ! pkg-config --exists "webkit2gtk-4.1 >= 2.38"; then
	need "$webview"
fi
if [ -n "$missing" ]; then
	echo "Nothing was built. Missing: $missing. Run: $install $missing" >&2
	exit 1
fi
if ! command -v cargo >/dev/null 2>&1; then
	echo "Nothing was built. Missing: Rust. Install it from https://rustup.rs" >&2
	exit 1
fi
exec cargo build --release --locked "$@"
