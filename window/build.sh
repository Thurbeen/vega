#!/bin/sh
set -eu
cd "$(dirname "$0")"

packages="" named=""
need() {
	packages="$packages $1"
	named="$named${named:+, }$1"
}

install=
compiler="a C compiler" config=pkg-config webview="webkit2gtk-4.1 with its development files"
if command -v apt-get >/dev/null 2>&1; then
	install="sudo apt-get install" compiler=build-essential webview=libwebkit2gtk-4.1-dev
elif command -v pacman >/dev/null 2>&1; then
	install="sudo pacman -S" compiler=gcc config=pkgconf webview=webkit2gtk-4.1
fi
command -v cc >/dev/null 2>&1 || need "$compiler"
command -v pkg-config >/dev/null 2>&1 || need "$config"
pkg-config --exists "webkit2gtk-4.1 >= 2.38" 2>/dev/null || need "$webview"

said=
command -v cargo >/dev/null 2>&1 || said=" Missing: Rust, from https://rustup.rs."
if [ -n "$named" ]; then
	said="$said Missing: $named."
	if [ -n "$install" ]; then
		said="$said Run: $install$packages"
	else
		said="$said Install them with your package manager."
	fi
fi
if [ -n "$said" ]; then
	echo "Nothing was built.$said" >&2
	exit 1
fi
exec cargo build --release --locked "$@"
