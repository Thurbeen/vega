#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
vega_bin="${VEGA_BIN:-}"
harness="${VEGA_HARNESS:-$here/crates/vega/harness/vega.toml}"
tools="fleet runtime-mux tmux jq"
[ -n "$vega_bin" ] || tools="$tools cargo"
for tool in $tools; do
	command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 2; }
done
[ -z "$vega_bin" ] || [ -x "$vega_bin" ] || { echo "missing: $vega_bin" >&2; exit 2; }
root=$(mktemp -d "${TMPDIR:-/tmp}/vega-proof.XXXXXX")
socket="vega-proof-$$"
mkdir -p "$root/bin" "$root/harnesses" "$root/home" "$root/mux" "$root/tmux"

scratch() {
	env -u TMUX -u TMUX_PANE -u FLEET_TASK -u FLEET_TASK_UID -u FLEET_SIGNAL_FILE -u FLEET_HARNESS \
		-u FLEET_HARNESS_DIR -u FLEET_EVENT_FILE PATH="$root/bin:$PATH" RUNTIME_MUX_SOCKET="$socket" \
		RUNTIME_MUX_DATA_DIR="$root/mux" TMUX_TMPDIR="$root/tmux" FLEET_CONFIG="$root/fleet.toml" "$@"
}
cleanup() {
	scratch tmux -L "$socket" kill-server 2>/dev/null || true
	scratch tmux -L "vega-proof-windows-$$" kill-server 2>/dev/null || true
	rm -rf "$root" 2>/dev/null || { sleep 3; rm -rf "$root"; }
}
trap cleanup EXIT
if [ -z "$vega_bin" ]; then
	(cd "$here" && cargo build --quiet --locked -p vega --bin vega)
	vega_bin="$here/target/debug/vega"
fi
cp "$vega_bin" "$root/bin/vega"
[ -z "${VEGA_ADAPTER:-}" ] || cp -R "$VEGA_ADAPTER" "$root/home/adapter"
passes() {
	for _ in 1 2 3 4; do
		scratch fleet reconcile --max-passes 8 >/dev/null 2>&1 || true
		sleep 2
	done
}
until_true() {
	for _ in 1 2 3 4 5 6 7 8; do
		eval "$1" && return 0
		passes
	done
	return 1
}
vega_pane() { scratch tmux -L "$socket" list-panes -a -F '#{pane_id} #{pane_current_command} #{pane_pid}' | awk '$2 == "vega"' | head -1; }
screen() { scratch tmux -L "$socket" capture-pane -p -t "$(vega_pane | cut -d' ' -f1)"; }
conversation() { scratch fleet get task vega | jq -r '.status.conversation // empty'; }
check() {
	if eval "$2"; then
		echo "ok    $1"
	else
		echo "FAIL  $1" >&2
		screen 2>/dev/null | sed 's/^/  screen: /' >&2 || true
		scratch fleet get task vega 2>/dev/null | jq -c '{phase: .status.phase, session: .status.sessionState, conversation: .status.conversation}' >&2 || true
		exit 1
	fi
}

printf 'version = 1\n\n[data]\ndir = "%s/data"\n\n[runtimes.mux]\nprogram = "runtime-mux"\ncallTimeoutMs = 10000\nkeyPrefix = "vegaproof%017d"\n' "$root" "$$" >"$root/fleet.toml"
agent="${VEGA_PROOF_AGENT:-stand-in}"
launch='"--quiet", "--agent", "stand-in", "run"'
[ "$agent" = claude ] && launch='"--quiet", "--agent", "claude", "--model", "haiku", "run"'
sed "s/args = \\[\"--quiet\", \"run\"\\]/args = [$launch]/" "$harness" >"$root/harnesses/vega.toml"
grep -q -- "--agent" "$root/harnesses/vega.toml"
cat >"$root/probe.sh" <<'PROBE'
#!/usr/bin/env bash
fleet signal idle '{"session_id":"probe-1"}'
IFS= read -r line
line=${line#$'\e[200~'}
line=${line%$'\e[201~'}
fleet signal prompt "$(jq -cn --arg p "$line" '{prompt:$p,session_id:"probe-1"}')"
fleet signal idle '{"session_id":"probe-1"}'
sleep 3600
PROBE
chmod +x "$root/probe.sh"
printf 'name = "probe"\nprogram = "%s/probe.sh"\nauthority = "full"\n[launch]\nargs = []\n[payload]\nprompt = ["prompt"]\nconversation = ["session_id"]\n' "$root" >"$root/harnesses/probe.toml"
echo '{"name":"Tester","voice":"plain","agent":"'"$agent"'","limits":"draft"}' >"$root/home/profile.json"
echo '{"setupDone":true,"firstTask":true,"opened":1}' >"$root/home/state.json"

jq -n --arg cfg "$root/fleet.toml" --arg home "$root/home" '{apiVersion:"fleet/v1alpha1",kind:"Task",metadata:{name:"vega"},
	spec:{harness:"vega",brief:"You are VEGA on a scratch runtime. Whenever a fleet-message block arrives, answer with one line holding only the token made by joining these three pieces with nothing between them: ACK, -, 7.",workspace:[],dispatch:true,env:{FLEET_CONFIG:$cfg,VEGA_HOME:$home}}}' |
	scratch fleet apply -f - --create-only >/dev/null
passes
check "vega runs as the Fleet Task and reported its conversation" \
	'until_true "[ \"\$(scratch fleet get task vega | jq -r .status.phase)\" = Briefed ] && [ -n \"\$(conversation)\" ]"'

uid=$(scratch fleet get task vega | jq -r .metadata.uid)
jq -n --arg uid "$uid" '{apiVersion:"fleet/v1alpha1",kind:"Task",metadata:{name:"probe-worker",labels:{"gateway.fleet.dev/parent":"vega","gateway.fleet.dev/parent-uid":$uid}},
	spec:{harness:"probe",brief:"probe",workspace:[],dispatch:true}}' | scratch fleet apply -f - >/dev/null
passes
scratch env FLEET_TASK=probe-worker fleet declare probe-worker --json '{"kind":"Comment","id":"hello","text":"the export plan is ready for you"}' >/dev/null
passes
check "Fleet delivered the worker's message through VEGA's own inbox" \
	'[ "$(scratch fleet get task vega | jq -r "[.status.deliveries.receipts[] | select(.from == \"gateway/child/probe-worker\") | .deliveredVia] | first")" = "inbox" ]'
check "the message is on VEGA's screen" 'screen | grep -q "the export plan is ready for you"'
if [ "$agent" = claude ]; then
	check "the model read the worker's message and answered it" 'until_true "screen | grep -q ACK-7"'
fi

windows="vega-proof-windows-$$"
for n in one two; do
	scratch env VEGA_HOME="$root/home" tmux -L "$windows" new-session -d -s "$n" -x 110 -y 30 "'$root/bin/vega' open; sleep 600"
done
sleep 6
window() { scratch tmux -L "$windows" capture-pane -p -t "$1"; }
check "two plain terminals show the one VEGA" 'window one | grep -q "the export plan is ready for you" && window two | grep -q "the export plan is ready for you"'
scratch tmux -L "$windows" send-keys -t one "typed in window one" Enter
sleep 4
check "what is typed in one window reaches VEGA and shows in the other" 'screen | grep -q "typed in window one" && window two | grep -q "typed in window one"'
check "both are viewers of the one session, not a second VEGA" '[ "$(scratch tmux -L "$socket" list-panes -a -F "#{pane_current_command}" | grep -c "^vega$")" -eq 1 ]'
mouse() { scratch tmux -L "$1" display -p -t "$2" '#{mouse_any_flag}'; }
click() {
	local line row before
	line=$(window "$1" | grep -n -m1 -- "$2") || return 1
	row=${line%%:*}
	before=$(LC_ALL=C.UTF-8 bash -c 'text=${1#*:}; text=${text%%"$2"*}; printf %s "${#text}"' _ "$line" "$2")
	scratch tmux -L "$windows" send-keys -t "$1" -l "$(printf '\033[<0;%d;%dM' "$((before + 1))" "$row")"
}
check "VEGA asks its own terminal for the mouse, and so does each window on it" \
	'[ "$(mouse "$socket" "$(vega_pane | cut -d" " -f1)")" = 1 ] && [ "$(mouse "$windows" one)" = 1 ] && [ "$(mouse "$windows" two)" = 1 ]'
click one "alt+h help"
sleep 3
check "a click in one window reaches VEGA and the help says how to select text" 'screen | grep -q "Select and copy" && window two | grep -q "Shift and drag"'
scratch tmux -L "$windows" send-keys -t one Escape
sleep 2
check "a key closes the help" '! screen | grep -q "Select and copy"'
for n in one two; do
	scratch tmux -L "$windows" send-keys -t "$n" C-]
done
sleep 3
check "leaving both windows leaves VEGA running" 'window one | grep -q "VEGA keeps running" && window two | grep -q "VEGA keeps running" && [ -n "$(vega_pane)" ]'
check "a window that left has its normal mouse back" '[ "$(mouse "$windows" one)" = 0 ] && [ "$(mouse "$windows" two)" = 0 ]'
scratch tmux -L "$windows" kill-server 2>/dev/null || true

talk=$(conversation)
before=$(vega_pane | cut -d' ' -f3)
kill -9 "$before"
passes
after=$(vega_pane | cut -d' ' -f3)
check "Fleet brought VEGA back after a kill" '[ -n "$after" ] && [ "$after" != "$before" ]'
check "it resumed the same conversation" 'tr "\0" " " </proc/"$after"/cmdline | grep -q -- "--resume $talk"'
check "the earlier conversation is on the screen again" 'screen | grep -q "You are VEGA on a scratch runtime"'
echo "All checks passed on a scratch store, runtime and home under $root (removed now)."
