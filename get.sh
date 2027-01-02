#!/bin/sh
{
	set -eu

	settings=${XDG_CONFIG_HOME:-$HOME/.config}
	fleet_config=${FLEET_CONFIG:-$settings/fleet/config.toml}
	releases=${VEGA_RELEASES:-https://github.com/Thurbeen/vega/releases}
	bin=$HOME/.local/bin
	PATH=$bin:$PATH
	try_again=${VEGA_FOR_WINDOW:+open VEGA again}
	try_again=${try_again:-paste the line again}

	stop() {
		echo "vega: $1" >&2
		exit 1
	}

	download() {
		curl -fsSL --proto-redir '=https' --retry 2 -o "$2" "$releases$1" ||
			stop "$releases$1 could not be downloaded. Check your connection, then $try_again. Nothing was changed."
	}

	target_of_this_machine() {
		machine=$(uname -m)
		case $(uname -s) in
		Linux)
			case $machine in
			x86_64 | aarch64) echo "$machine-unknown-linux-musl" ;;
			*) stop "VEGA has no release for a $machine processor" ;;
			esac
			;;
		Darwin)
			[ "$machine" = arm64 ] || [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] ||
				stop "VEGA has no release for a Mac with an Intel processor, because Fleet has none."
			macos=$(sw_vers -productVersion)
			[ "${macos%%.*}" -ge 26 ] ||
				stop "VEGA needs macOS 26 or newer, and this Mac has macOS $macos. Every Mac with Apple silicon can run macOS 26."
			echo aarch64-apple-darwin
			;;
		*) stop "VEGA runs on Linux, on macOS, and on Windows inside WSL: paste the line in a WSL terminal there." ;;
		esac
	}

	newest_version_for_this_machine() {
		download .atom "$new/feed"
		for listed in $(grep -o 'releases/tag/v[0-9][0-9A-Za-z.-]*' "$new/feed" | cut -d/ -f3); do
			download_sums "$listed"
			if grep -q "  vega-$listed-$target.tar.gz\$" "$new/sums"; then
				echo "$listed"
				return
			fi
		done
	}

	download_sums() {
		download "/download/$1/vega-$1-sha256sums.txt" "$new/sums"
	}

	unpack_release() {
		archive=vega-$1-$target.tar.gz
		echo "Downloading VEGA ${1#v}" >&2
		download "/download/$1/$archive" "$new/$archive"
		download_sums "$1"
		(cd "$new" && grep "  $archive\$" sums | $sha256 -c - >/dev/null 2>&1) ||
			stop "$archive is not the file that was released. Nothing was changed."
		mkdir "$new/$2"
		tar -xzof "$new/$archive" -C "$new/$2" --strip-components=1
	}

	same() {
		[ -f "$2" ] && [ "$($sha256 <"$1")" = "$($sha256 <"$2")" ]
	}

	refuse_linked_folders() {
		(cd "$new/vega" && find . -type d) | sed 's#^\./##' | while read -r place; do
			[ ! -L "$folder/$place" ] ||
				stop "$folder/$place is a link, and an update writes only in VEGA's own folder. Put a real folder in its place, then $try_again. Nothing was changed."
		done
	}

	keep_what_differs() {
		echo "Looking for files that differ from the release you have" >&2
		[ "$installed" = 0 ] || unpack_release "v$installed" installed
		kept=
		(cd "$new/vega" && find . ! -type d ! -path ./vega) | sed 's#^\./##' | while read -r file; do
			[ -L "$folder/$file" ] || [ -e "$folder/$file" ] || continue
			if [ ! -L "$folder/$file" ]; then
				same "$folder/$file" "$new/installed/$file" && continue
				same "$folder/$file" "$new/vega/$file" && continue
			fi
			kept=${kept:-$(mktemp -d "$folder.kept.XXXXXX")}
			mkdir -p "$(dirname "$kept/$file")"
			cp -P "$folder/$file" "$kept/$file"
			[ ! -L "$folder/$file" ] || rm "$folder/$file"
			echo "$file differs from the release. What you had is in $kept/$file" >&2
		done
	}

	is_newer() {
		[ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]
	}

	update_files() {
		mv "$new/vega/vega" "$new/program"
		[ ! -d "$new/vega/VEGA.app" ] || rm -rf "$folder/VEGA.app"
		cp -Rf "$new/vega/." "$folder/"
		: >"$restart_due"
		mv -f "$new/program" "$folder/vega"
	}

	runs_vega() {
		[ "$1" = vega ] ||
			grep -Eqs '^[[:space:]]*program[[:space:]]*=[[:space:]]*"([^"]*/)?vega"' "$(dirname "$fleet_config")/harnesses/$1.toml"
	}

	tasks_here() {
		[ -f "$fleet_config" ] || return 0
		listed=$(fleet list task --json 2>/dev/null) || return 1
		found=$(printf '%s' "$listed" |
			jq -r --arg folder "$folder" '($folder | split("/") | map(@uri) | join("/")) as $here
				| (.items? // .)[] | select(.spec.workspace[0] == "file://\($here)/workspace")
				| select(.metadata.deletionTimestamp == null)
				| "\(.spec.harness) \(if .status.session then "started" else "new" end) \(.metadata.name)"' 2>/dev/null) || return 1
		printf '%s\n' "$found" | while read -r harness state name; do
			if [ -n "$name" ] && runs_vega "$harness"; then
				case $state in *"${1:-}"*) echo "$name" ;; esac
			fi
		done
	}

	restart() {
		address=$settings/vega/window-url
		[ "$1" = vega ] || address=$settings/vega/tasks/$1/window-url
		before=$(cat "$address" 2>/dev/null) || before=
		fleet restart "$1" >/dev/null || return 1
		looks=0
		while [ -n "$before" ] && [ "$before" = "$(cat "$address" 2>/dev/null)" ] && [ "$looks" -lt 60 ]; do
			looks=$((looks + 1))
			sleep 1
		done
	}

	restart_all() {
		if ! old=$(tasks_here started); then
			echo "vega: Fleet did not say which sessions run the old VEGA. Paste the line again later: it restarts them." >&2
			return 0
		fi
		failed=
		for name in $old; do
			echo "Restarting VEGA's session $name" >&2
			restart "$name" || failed="$failed $name"
		done
		if [ -n "$failed" ]; then
			echo "vega: Fleet did not restart$failed, where the old VEGA still runs. Paste the line again later to retry." >&2
			return 0
		fi
		rm -f "$restart_due"
	}

	main() {
		target=$(target_of_this_machine)
		sha256=sha256sum
		command -v sha256sum >/dev/null 2>&1 || sha256="shasum -a 256"
		case "$#:${1:-}" in
		0:) task= ;;
		2:--task) task=$2 ;;
		1:--task=*) task=${1#--task=} ;;
		*) stop "this line takes only --task NAME" ;;
		esac
		if [ $# -gt 0 ]; then
			printf '%s' "$task" | grep -Eq '^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$' ||
				stop "'$task' cannot be the name of a Task: use lowercase letters, digits, - and ."
		fi
		for tool in curl tar gzip "${sha256%% *}"; do
			command -v "$tool" >/dev/null 2>&1 ||
				stop "$tool is missing. Install it with your package manager, then $try_again."
		done

		mkdir -p "$bin"
		folder=${XDG_DATA_HOME:-$HOME/.local/share}/${task:-vega}
		installed=
		if [ -e "$bin/vega" ]; then
			folder=$(dirname "$(readlink -f "$bin/vega")")
			[ -d "$folder/workspace" ] ||
				stop "$bin/vega is in $folder, without the other files of a release. Update it the way you installed it."
			[ ! -e "$folder/.git" ] || [ -f "$folder/vega.toml" ] ||
				stop "$folder is a git checkout with no release unpacked in it. Update it there, with git."
		elif [ -d "$folder/workspace" ] && [ -f "$folder/vega" ]; then
			ln -sfn "$folder/vega" "$bin/vega"
		elif [ -e "$folder" ]; then
			stop "$folder is there already, without a VEGA. Move it away, then $try_again."
		fi
		if [ -e "$bin/vega" ]; then
			installed=$("$bin/vega" version 2>/dev/null | cut -d' ' -f2)
			installed=${installed:-0}
		fi
		restart_due=$folder/.restart-due

		mkdir -p "$(dirname "$folder")"
		new=$(mktemp -d "$folder.new.XXXXXX")
		trap 'rm -rf "$new"' EXIT
		trap 'exit 1' HUP INT TERM PIPE
		version=$(newest_version_for_this_machine)
		[ -n "$version" ] || stop "no release for $target was found at $releases"
		if [ -z "$installed" ]; then
			unpack_release "$version" vega
			mv "$new/vega" "$folder"
			ln -sfn "$folder/vega" "$bin/vega"
		elif is_newer "${version#v}" "$installed"; then
			unpack_release "$version" vega
			refuse_linked_folders
			keep_what_differs
			update_files
			echo "The files of VEGA are now ${version#v}" >&2
		fi
		if [ -e "$restart_due" ]; then restart_all; fi
		rm -rf "$new"
		trap - EXIT HUP INT TERM PIPE

		if [ -d "$folder/VEGA.app" ] && [ -z "${VEGA_FOR_WINDOW:-}" ] &&
			open ${task:+-n} "$folder/VEGA.app" ${task:+--args --task "$task"}; then
			return
		fi
		if [ -z "$task" ]; then
			here=$(tasks_here) || here=
			[ "$(printf '%s\n' "$here" | grep -c .)" -ne 1 ] || task=$here
		fi
		exec "$bin/vega" start ${VEGA_FOR_WINDOW:+--for-window} ${task:+--task "$task"}
	}

	main "$@"
}
