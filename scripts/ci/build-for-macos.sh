#!/usr/bin/env bash
set -euo pipefail

usage="usage: build-for-macos.sh <version> <output directory>"
version="${1:?$usage}"
out="${2:?$usage}"
target=aarch64-apple-darwin
cd "$(dirname "$0")/../.."
VEGA_RELEASE_VERSION="${version#v}" cargo build --release --locked --target "$target" -p vega --bin vega
(cd window && cargo build --release --locked)
built="target/$target/release"
scripts/ci/app-for-macos.sh "$version" window/target/release/vega-window "$built"
scripts/ci/pack.sh "$version" "$target" "$built" "$out"
scripts/ci/check-archive.sh "$version" "$target" "$out"
