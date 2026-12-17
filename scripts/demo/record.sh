#!/usr/bin/env bash
set -euo pipefail

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
	cat <<'EOF'
Usage: scripts/demo/record.sh [OUTPUT_DIRECTORY]

Records the demo from the real program with its default setup: a first run
with Enter at every step, the first Task, its question answered in the plan
viewer, the result, a conversation, then VEGA closed and opened again.

It runs on a scratch Fleet store and a scratch home that it removes at the
end, and writes vega-demo.mp4, vega-demo.gif, vega-demo.png and one frame a
second under vega-demo-frames/ into OUTPUT_DIRECTORY (default: demo-out, which git
ignores). The conversation is a real one with the signed-in claude, so look
at every frame before you publish the files. They go on a GitHub release,
never into git.

Needs: tmux, vhs with ttyd, ffmpeg, fleet, claude and gh signed in, and vega
(VEGA_BIN, or cargo to build it). The first run must find nothing it cannot
fix, or the recording stops and says so in its last caption.
EOF
	exit 0
fi

here=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-$here/demo-out}
vega_bin=${VEGA_BIN:-}
tools="tmux vhs ttyd ffmpeg fleet claude gh"
[ -n "$vega_bin" ] || tools="$tools cargo"
for tool in $tools; do
	command -v "$tool" >/dev/null || {
		echo "record.sh: $tool is not on PATH" >&2
		exit 1
	}
done
if [ -z "$vega_bin" ]; then
	(cd "$here" && cargo build --quiet --release --locked -p vega --bin vega)
	vega_bin=$here/target/release/vega
fi

mkdir -p "$out"
out=$(cd "$out" && pwd)
root=$(mktemp -d "${TMPDIR:-/tmp}/vega-demo.XXXXXX")
socket=vega-demo-$$
mux() { tmux -L "$socket" "$@"; }
driver=
cleanup() {
	[ -z "$driver" ] || kill "$driver" 2>/dev/null || true
	mux kill-server 2>/dev/null || true
	rm -rf "$root"
}
trap cleanup EXIT

mkdir -p "$root/bin" "$root/desk"
cp "$vega_bin" "$root/bin/vega"
cat >"$root/tmux.conf" <<'EOF'
set -g escape-time 0
set -g status on
set -g status-position bottom
set -g status-style "reverse,bold"
set -g status-left-length 200
set -g status-left ""
set -g status-right ""
set -g window-status-format ""
set -g window-status-current-format ""
EOF

unset FLEET_TASK FLEET_TASK_UID FLEET_SIGNAL_FILE FLEET_EVENT_FILE FLEET_HARNESS FLEET_HARNESS_DIR FLEET_BIN VEGA_SOCKET TMUX
export VEGA_HOME="$root/home"
export FLEET_CONFIG="$root/fleet/fleet.toml"
export VEGA_NO_BROWSER=1
export PATH="$root/bin:$PATH"

mux -f "$root/tmux.conf" new-session -d -x 120 -y 33 -c "$root/desk" \
	"env PS1='$ ' bash --norc --noprofile"

screen() { mux capture-pane -p; }
caption() { mux set -g status-left "  $1"; }
key() { mux send-keys "$@"; }
slowly() {
	local text=$1 i
	for ((i = 0; i < ${#text}; i++)); do
		mux send-keys -l -- "${text:i:1}"
		sleep 0.05
	done
}
until_screen() {
	local pattern=$1 tries=${2:-240}
	while ! screen | grep -Eq "$pattern"; do
		tries=$((tries - 1))
		[ "$tries" -gt 0 ] || {
			caption "the recording stopped: never saw $pattern"
			return 1
		}
		sleep 0.5
	done
}
until_gone() {
	local pattern=$1 tries=${2:-360}
	while screen | grep -Eq "$pattern"; do
		tries=$((tries - 1))
		[ "$tries" -gt 0 ] || {
			caption "the recording stopped: $pattern stayed"
			return 1
		}
		sleep 0.5
	done
}

play() {
	while [ -z "$(mux list-clients 2>/dev/null)" ]; do sleep 0.2; done
	sleep 1

	caption "Start VEGA in any terminal"
	sleep 1.5
	slowly "vega"
	sleep 0.6
	key Enter
	until_screen "Press any key"
	sleep 3

	caption "First run: Enter at every step"
	key Enter
	until_screen "What VEGA needs"
	local tries=240
	while ! screen | grep -Eq "Ready. enter continues|1 of 5"; do
		tries=$((tries - 1))
		[ "$tries" -gt 0 ] || {
			caption "the recording stopped: the first run has a gap it cannot fix"
			return 1
		}
		sleep 0.5
		if screen | grep -q "fix it now" && ! screen | grep -Eq "working|taking that|Not taken"; then
			sleep 3
			key Enter
			sleep 1.5
		fi
	done
	sleep 3
	if screen | grep -q "Ready. enter continues"; then key Enter; fi
	for step in 1 2 3 4 5; do
		until_screen "$step of 5"
		sleep 2.6
		key Enter
	done

	until_screen "A first success"
	caption "Ask for a first piece of work"
	sleep 4
	key Enter
	sleep 1.5
	caption "Dispatched: a worker starts"

	until_screen "asks about its plan"
	caption "The worker asks a question"
	sleep 4
	key C-p

	until_screen "Tone of the greeting"
	caption "Read its plan, answer with a key"
	sleep 5
	key 1
	sleep 2
	key s
	sleep 3.5
	key Enter
	until_screen "Sent to first-light"
	caption "The answer goes back through Fleet"
	sleep 2.5
	key Enter

	until_screen "finished: shipped"
	caption "The result comes back"
	sleep 5

	caption "Talk to VEGA"
	slowly "What did first-light deliver?"
	sleep 0.6
	key Enter
	sleep 2
	until_gone "VEGA is thinking"
	sleep 4

	caption "Close it"
	sleep 1.5
	key C-c
	until_screen '^\$ *$'
	sleep 1.5

	caption "Open it again: the conversation is still there"
	slowly "vega"
	sleep 0.6
	key Enter
	until_screen "Tell VEGA what you need"
	sleep 6

	caption "VEGA, Mission Control for Fleet  ·  github.com/Thurbeen/vega"
	sleep 1
	key C-c
}
play &
driver=$!

cat >"$root/demo.tape" <<EOF
Output "$out/vega-demo.mp4"
Set Shell bash
Set FontSize 26
Set Width 1920
Set Height 1080
Set Padding 16
Set Framerate 20
Hide
Type "tmux -L $socket attach"
Enter
Sleep 1s
Show
Wait+Screen@900s /Mission Control for Fleet  ·|the recording stopped/
Sleep 4s
EOF
(cd "$root/desk" && vhs -q "$root/demo.tape")
wait "$driver" || {
	echo "record.sh: the recording stopped early; see the last caption in $out/vega-demo.mp4" >&2
	exit 1
}
driver=

frames=$out/vega-demo-frames
rm -rf "$frames"
mkdir "$frames"
ffmpeg -loglevel error -y -i "$out/vega-demo.mp4" -vf fps=1 "$frames/%03d.png"
ffmpeg -loglevel error -y -i "$out/vega-demo.mp4" \
	-vf "fps=6,scale=1000:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=48[p];[b][p]paletteuse=dither=none" \
	"$out/vega-demo.gif"
still=$(find "$frames" -name '*.png' | sort | tail -n 12 | sed -n 1p)
ffmpeg -loglevel error -y -i "$still" -vf scale=960:-1 "$out/vega-demo.png"
ls -l "$out"/vega-demo.*
echo "Look at every frame under $frames before publishing."
