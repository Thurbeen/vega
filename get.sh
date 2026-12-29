#!/bin/sh
set -eu

settings=${XDG_CONFIG_HOME:-$HOME/.config}
releases=${VEGA_RELEASES:-https://github.com/Thurbeen/vega/releases}

stop() {
	echo "vega: $1" >&2
	exit 1
}

download() {
	curl -fsSL --retry 2 -o "$2" "$releases$1" ||
		stop "$releases did not answer. Check your connection, then paste the line again. Nothing was changed."
}

newest_version() {
	download .atom "$new/feed"
	grep -o 'releases/tag/v[0-9][0-9A-Za-z.-]*' "$new/feed" | head -n 1 | cut -d/ -f3
}

unpack_release() {
	archive=vega-$version-$(uname -m)-unknown-linux-musl.tar.gz
	echo "Downloading VEGA ${version#v}" >&2
	download "/download/$version/$archive" "$new/$archive"
	download "/download/$version/vega-$version-sha256sums.txt" "$new/sums"
	(cd "$new" && grep "  $archive\$" sums | sha256sum -c - >/dev/null 2>&1) ||
		stop "$archive is not the file that was released. Nothing was changed."
	mkdir "$new/vega"
	tar -xzf "$new/$archive" -C "$new/vega" --strip-components=1
}

is_newer() {
	[ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]
}

update_files() {
	mv "$new/vega/vega" "$new/program"
	cp -R "$new/vega/." "$folder/"
	mv -f "$new/program" "$folder/vega"
}

tasks_here() {
	[ -f "${FLEET_CONFIG:-$settings/fleet/config.toml}" ] || return 0
	fleet list task --json 2>/dev/null |
		jq -r --arg folder "$folder" '($folder | split("/") | map(@uri) | join("/")) as $here
			| (.items? // .)[]
			| select(.spec.harness == "vega" and .spec.workspace[0] == "file://\($here)/workspace")
			| .metadata.name' 2>/dev/null || true
}

restart() {
	address=$settings/vega
	[ "$1" = vega ] || address=$address/tasks/$1
	before=$(cat "$address/window-url" 2>/dev/null) || return 0
	fleet restart "$1" >/dev/null || return 0
	looks=0
	while [ "$before" = "$(cat "$address/window-url" 2>/dev/null)" ] && [ "$looks" -lt 60 ]; do
		looks=$((looks + 1))
		sleep 1
	done
}

main() {
	[ "$(uname -s)" = Linux ] ||
		stop "VEGA runs on Linux, and on Windows inside WSL: paste the line in a WSL terminal there."
	case $(uname -m) in
	x86_64 | aarch64) ;;
	*) stop "VEGA has no release for a $(uname -m) processor" ;;
	esac
	for tool in curl tar gzip sha256sum; do
		command -v "$tool" >/dev/null 2>&1 ||
			stop "$tool is missing. Install it with your package manager, then paste the line again."
	done
	task=vega
	[ "${1:-}" != --task ] || task=${2:?--task needs a name}
	bin=$HOME/.local/bin
	PATH=$bin:$PATH
	folder=${XDG_DATA_HOME:-$HOME/.local/share}/$task
	installed=
	if [ -x "$bin/vega" ]; then
		folder=$(dirname "$(readlink -f "$bin/vega")")
		installed=$("$bin/vega" version | cut -d' ' -f2)
		[ -d "$folder/workspace" ] && [ ! -e "$folder/.git" ] ||
			stop "$bin/vega is not from a release: $folder. Update it the way you installed it."
	elif [ -e "$folder" ]; then
		stop "$folder is there already, without a VEGA that runs. Move it away, then paste the line again."
	fi

	mkdir -p "$(dirname "$folder")" "$bin"
	new=$(mktemp -d "$folder.new.XXXXXX")
	trap 'rm -rf "$new"' EXIT
	trap 'exit 1' HUP INT TERM
	version=$(newest_version)
	[ -n "$version" ] || stop "no release was found at $releases"
	if [ -z "$installed" ]; then
		unpack_release
		mv "$new/vega" "$folder"
		ln -s "$folder/vega" "$bin/vega"
	elif is_newer "${version#v}" "$installed"; then
		unpack_release
		update_files
		echo "VEGA $installed is now ${version#v}" >&2
		for name in $(tasks_here); do
			restart "$name"
		done
	fi
	rm -rf "$new"
	trap - EXIT HUP INT TERM

	here=$(tasks_here)
	if [ $# -eq 0 ] && [ "$(printf '%s\n' "$here" | grep -c .)" -eq 1 ]; then
		set -- --task "$here"
	fi
	exec "$bin/vega" start "$@"
}

main "$@"
