#!/usr/bin/env bash
set -euo pipefail

release() {
	echo "should_release=$1" >>"$GITHUB_OUTPUT"
	echo "version=$2" >>"$GITHUB_OUTPUT"
}

if [ -n "${FORCED_VERSION:-}" ]; then
	if ! printf '%s' "${FORCED_VERSION#v}" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
		echo "not a version: $FORCED_VERSION" >&2
		exit 1
	fi
	if [ -n "$(git tag --list "v${FORCED_VERSION#v}")" ]; then
		echo "v${FORCED_VERSION#v} is already released." >&2
		exit 1
	fi
	release true "v${FORCED_VERSION#v}"
	exit 0
fi
if [ "${EVENT:-}" = "push" ] && [ -z "$(git tag --list 'v*')" ]; then
	echo "No release exists yet: the first one is started by hand."
	release false ""
	exit 0
fi
RAW="$(cog bump --auto --disable-bump-commit --dry-run || true)"
echo "cog output: $RAW"
VERSION="$(printf '%s\n' "$RAW" | grep -oE '^v?[0-9]+\.[0-9]+\.[0-9]+' | head -1 || true)"
LAST="$(git tag --list 'v[0-9]*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | head -1 || true)"
LAST="${LAST#v}"
VERSION="${VERSION#v}"
if [ -n "$VERSION" ] && [ "${LAST%%.*}" = 0 ] && [ "${VERSION%%.*}" != 0 ]; then
	MINOR="${LAST#0.}"
	VERSION="0.$((${MINOR%%.*} + 1)).0"
	echo "$LAST is 0.x: a breaking change gives $VERSION; 1.0.0 is released by hand."
fi
if [ -n "$VERSION" ]; then
	release true "v$VERSION"
else
	echo "No commit since the last tag calls for a release."
	release false ""
fi
