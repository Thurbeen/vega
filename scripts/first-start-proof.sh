#!/usr/bin/env bash
set -euo pipefail

usage="usage: first-start-proof.sh <vega archive for Linux> [image...]"
archive=$(realpath "${1:?$usage}")
shift
images=("$@")
[ ${#images[@]} -gt 0 ] || images=(ubuntu:24.04 debian:13 archlinux:latest)
engine=${CONTAINER_ENGINE:-podman}
results=$(mktemp -d)
trap 'rm -rf "$results"' EXIT

in_the_container() {
	set -eu
	if command -v pacman >/dev/null; then
		pacman -Sy --noconfirm --needed curl >/dev/null 2>&1
	else
		apt-get update -qq && apt-get install -y -qq --no-install-recommends curl ca-certificates >/dev/null 2>&1
	fi
	rm -rf /var/lib/apt/lists/* /var/lib/pacman/sync/*
	useradd -m ada
	cat >/start.sh <<'AS_ADA'
set -eu
mkdir -p ~/.local/bin ~/.local/share/vega
tar -xzf /vega.tar.gz -C ~/.local/share/vega --strip-components=1
ln -s ~/.local/share/vega/vega ~/.local/bin/vega
~/.local/bin/vega setup --yes --json || true
AS_ADA
	as_ada() { su ada -c "sh $1"; }
	as_ada /start.sh >/first 2>&1
	needs=$(grep -o '"command":"sudo [^"]*"' /first | tail -1 | cut -d'"' -f4)
	echo "asks for: $needs"
	test -n "$needs"
	if grep -q '"event":"doing"' /first; then echo "it did something before the packages were there"; exit 1; fi
	DEBIAN_FRONTEND=noninteractive sh -c "${needs//sudo /}" >/dev/null 2>&1
	sed -i '/^mkdir\|^tar\|^ln/d' /start.sh
	as_ada /start.sh >/second 2>&1
	grep '"event":"\(doing\|done\|failed\)"' /second || true
	export PATH="/home/ada/.local/bin:$PATH"
	tail -40 /second | grep '"event":"parts"' | tail -1 |
		jq -r '.parts[] | "\(.state) \(.part): \(.detail)"' | tee /parts
	test "$(grep -c '^missing ' /parts)" = 2
	grep -q '^missing sign-in' /parts
	grep -q '^missing forge' /parts
	echo 'PATH=$HOME/.local/bin:$PATH fleet get task vega' >/task.sh
	as_ada /task.sh | jq -e '.spec.harness == "vega" and .spec.keepAlive' >/dev/null
	as_ada /start.sh >/third 2>&1
	if grep -q '"event":"doing"' /third; then echo "it repeated what was done"; exit 1; fi
	cat >/open.sh <<'AS_ADA'
PATH=$HOME/.local/bin:$PATH
vega start >/dev/null
curl -fsS "$(cat ~/.config/vega/window-url)state"
AS_ADA
	as_ada /open.sh >/opened
	jq -e '.task == "vega" and .agent and (.setup | not)' /opened >/dev/null
	echo "PROVED"
}

for image in "${images[@]}"; do
	(
		"$engine" run --rm -v "$archive:/vega.tar.gz:ro" "docker.io/library/$image" \
			bash -c "$(declare -f in_the_container); in_the_container" >"$results/${image//[:\/]/-}" 2>&1 || true
	) &
done
wait
failed=0
for image in "${images[@]}"; do
	echo "== $image"
	cat "$results/${image//[:\/]/-}"
	grep -qx PROVED "$results/${image//[:\/]/-}" || failed=1
done
exit "$failed"
