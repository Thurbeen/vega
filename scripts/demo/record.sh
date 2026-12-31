#!/usr/bin/env bash
set -euo pipefail

usage="usage: record.sh --check | record.sh FOLDER"
case "${1:-}" in
--check) out="" ;;
"" | -*) echo "$usage" >&2 && exit 2 ;;
*) out="$1" ;;
esac
chrome="${CHROME_BIN:-/usr/bin/chromium}"
tools="node fleet git mktemp"
[ -n "${VEGA_BIN:-}" ] || tools="$tools curl tar sha256sum uname"
[ -z "$out" ] || tools="$tools ffmpeg"
for tool in $tools "$chrome"; do
	command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 2; }
done
here=$(cd "$(dirname "$0")" && pwd)
[ -d "$here/../../crates/vega/page/node_modules/playwright-core" ] ||
	{ echo "missing: playwright-core. Run pnpm install in crates/vega/page" >&2; exit 2; }
if [ -n "$out" ]; then
	mkdir -p "$out"
	out=$(cd "$out" && pwd)
fi

root=$(mktemp -d "${TMPDIR:-/tmp}/vega-film.XXXXXX")
if [ -n "${KEEP:-}" ]; then echo "kept: $root"; else trap 'rm -rf "$root"' EXIT; fi
VEGA_FILM_OWNER=$(git config user.name || true)
export VEGA_FILM_OWNER
mkdir "$root/bin" "$root/shots"

newest_release() {
	local releases=https://github.com/Thurbeen/vega/releases version name
	version=$(curl -fsSL "$releases.atom" | grep -o 'releases/tag/v[0-9][0-9A-Za-z.-]*' | head -n 1 | cut -d/ -f3)
	name="vega-$version-$(uname -m)-unknown-linux-musl"
	mkdir "$root/release"
	curl -fsSL -o "$root/release/$name.tar.gz" "$releases/download/$version/$name.tar.gz"
	curl -fsSL -o "$root/release/sums" "$releases/download/$version/vega-$version-sha256sums.txt"
	(cd "$root/release" && sha256sum --quiet --ignore-missing -c sums)
	tar -xzf "$root/release/$name.tar.gz" -C "$root/release" --strip-components=1
	ln -s "$root/release/vega" "$root/bin/vega"
}
if [ -n "${VEGA_BIN:-}" ]; then ln -s "$(realpath "$VEGA_BIN")" "$root/bin/vega"; else newest_release; fi
for tool in node fleet; do ln -s "$(command -v "$tool")" "$root/bin/$tool"; done

echo "$("$root/bin/vega" version), $(fleet --version)"
if [ -z "$out" ]; then
	node "$here/film.mjs" "$root"
	exit
fi
node "$here/film.mjs" "$root" "$root/shots"

cd "$root/shots"
quiet=(ffmpeg -v error -nostdin -y)
lossless=(-c:v libx264 -preset ultrafast -qp 0 -pix_fmt yuv444p)
while read -r name frames speed; do
	if [ -f "$name.txt" ]; then picture=(-f concat -safe 0 -i "$name.txt"); else picture=(-loop 1 -i "$name.png"); fi
	"${quiet[@]}" "${picture[@]}" -loop 1 -i "$name.caption.png" -filter_complex \
		"[0:v]setpts=PTS/$speed,fps=30,scale=1920:930,setsar=1,format=yuv444p,tpad=stop_mode=clone:stop=-1[window];[1:v]fps=30,setsar=1,format=yuv444p[words];[window][words]vstack" \
		-frames:v "$frames" "${lossless[@]}" "$name.mp4"
	echo "file '$name.mp4'" >>film.txt
done <shots
"${quiet[@]}" -f concat -i film.txt -c copy film.mp4
for pass in 1 2; do
	if [ "$pass" = 1 ]; then to=(-f null /dev/null); else to=(-movflags +faststart "$out/vega-tour.mp4"); fi
	"${quiet[@]}" -i film.mp4 -an -c:v libx264 -preset slow -b:v 780k -maxrate 3M -bufsize 6M -pix_fmt yuv420p -pass "$pass" "${to[@]}"
done
"${quiet[@]}" -sseof -0.2 -i plan.mp4 -frames:v 1 "$out/vega-tour-poster.png"
"${quiet[@]}" -ss 0.5 -t 3.5 -i sky.mp4 -t 2 -i card.mp4 -ss 0.5 -t 3.5 -i plan.mp4 -t 1 -i send.mp4 -filter_complex \
	"[0:v][1:v][2:v][3:v]concat=n=4,fps=10,scale=800:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
	"$out/vega-tour.gif"
cp captions.vtt "$out/vega-tour.vtt"
ls -l "$out"/vega-tour*
