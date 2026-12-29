#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
vega_bin="${VEGA_BIN:-}"
harness="${VEGA_HARNESS:-$here/crates/vega/harness/vega.toml}"
tools="fleet runtime-mux tmux jq curl"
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
window() { curl -fsS --max-time 10 "$(cat "$root/home/window-url")$1"; }
act() {
	local url origin
	url=$(cat "$root/home/window-url")
	origin=${url%%/s/*}
	curl -fsS --max-time 30 -H "Origin: $origin" -H 'Content-Type: application/json' -d "$1" "${url}act"
}
shows() { window state | jq -e --arg text "$1" '[.log[].text | select(contains($text))] != []' >/dev/null; }
brief_is_quiet() { window state | jq -e '[(.log[] | select(.who == "you")), .queued[] | .text | select(contains("You are VEGA on a scratch runtime"))] == []' >/dev/null; }
conversation() { scratch fleet get task vega | jq -r '.status.conversation // empty'; }
check() {
	if eval "$2"; then
		echo "ok    $1"
	else
		echo "FAIL  $1" >&2
		window state 2>/dev/null | jq . | sed 's/^/  window: /' >&2 || true
		scratch tmux -L "$socket" list-panes -a -F '#{pane_id}' 2>/dev/null | while read -r pane; do
			scratch tmux -L "$socket" capture-pane -p -t "$pane" | sed 's/^/  pane: /' >&2
		done || true
		scratch fleet get task vega 2>/dev/null | jq -c '{phase: .status.phase, session: .status.sessionState, conversation: .status.conversation, conditions: [.status.conditions[]? | {type, status, message}]}' >&2 || true
		exit 1
	fi
}

printf 'version = 1\n\n[data]\ndir = "%s/data"\n\n[runtimes.mux]\nprogram = "runtime-mux"\ncallTimeoutMs = 10000\nkeyPrefix = "vegaproof%017d"\n' "$root" "$$" >"$root/fleet.toml"
agent="${VEGA_PROOF_AGENT:-stand-in}"
launch='"--agent", "stand-in", "serve"'
[ "$agent" = claude ] && launch='"--agent", "claude", "--model", "haiku", "serve"'
sed "s/args = \\[\"serve\"\\]/args = [$launch]/" "$harness" >"$root/harnesses/vega.toml"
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

jq -n --arg cfg "$root/fleet.toml" --arg home "$root/home" '{apiVersion:"fleet/v1alpha1",kind:"Task",metadata:{name:"vega"},
	spec:{harness:"vega",brief:"You are VEGA on a scratch runtime. Whenever a fleet-message block arrives, answer with one line holding only the token made by joining these three pieces with nothing between them: ACK, -, 7.",workspace:[],dispatch:true,keepAlive:true,pauseAfterMs:1000,env:{FLEET_CONFIG:$cfg,VEGA_HOME:$home}}}' |
	scratch fleet apply -f - --create-only >/dev/null
passes
check "vega runs as the Fleet Task and reported its conversation" \
	'until_true "[ \"\$(scratch fleet get task vega | jq -r .status.phase)\" = Briefed ] && [ -n \"\$(conversation)\" ]"'

if [ "$agent" != claude ]; then
	check "the agent answered the brief" 'until_true "shows Understood."'
fi
check "the brief is not shown as a message of yours" brief_is_quiet

uid=$(scratch fleet get task vega | jq -r .metadata.uid)
jq -n --arg uid "$uid" '{apiVersion:"fleet/v1alpha1",kind:"Task",metadata:{name:"probe-worker",labels:{"gateway.fleet.dev/parent":"vega","gateway.fleet.dev/parent-uid":$uid}},
	spec:{harness:"probe",brief:"probe",workspace:[],dispatch:true}}' | scratch fleet apply -f - >/dev/null
passes
scratch env FLEET_TASK=probe-worker fleet declare probe-worker --json '{"kind":"Comment","id":"hello","text":"the export plan is ready for you"}' >/dev/null
passes
check "Fleet delivered the worker's message through VEGA's own inbox" \
	'[ "$(scratch fleet get task vega | jq -r "[.status.deliveries.receipts[] | select(.from == \"gateway/child/probe-worker\") | .deliveredVia] | first")" = "inbox" ]'
check "the raw message stays out of VEGA's window" '! shows "the export plan is ready for you"'
if [ "$agent" = claude ]; then
	check "the model read the worker's message and answered it" 'until_true "shows ACK-7"'
fi

for _ in one two; do
	curl -sN --max-time 4 "$(cat "$root/home/window-url")events" >"$root/seen" &
done
act '{"op":"say","text":"typed in the window"}'
wait
check "what is typed in a window reaches VEGA and shows in the others" 'grep -q "typed in the window" "$root/seen"'
check "closing the windows leaves the one VEGA running" 'shows "typed in the window" && [ "$(scratch tmux -L "$socket" list-panes -a -F "#{pane_current_command}" | grep -c "^vega$")" -eq 1 ]'
passes
check "Fleet does not pause an idle VEGA" '[ "$(scratch fleet get task vega | jq -r "[.status.conditions[]? | select(.type == \"Paused\" and .status == \"True\")] | length")" = 0 ] && shows "typed in the window"'

talk=$(conversation)
before=$(vega_pane | cut -d' ' -f3)
kill -9 "$before"
passes
after=$(vega_pane | cut -d' ' -f3)
check "Fleet brought VEGA back after a kill" '[ -n "$after" ] && [ "$after" != "$before" ]'
check "it resumed the same conversation" 'tr "\0" " " </proc/"$after"/cmdline | grep -q -- "--resume $talk"'
check "the window has a new address, and the brief is still no message of yours" 'until_true "window state >/dev/null" && brief_is_quiet'
if [ "$agent" = claude ]; then
	check "the earlier conversation is back" 'until_true "shows \"typed in the window\""'
fi
echo "All checks passed on a scratch store, runtime and home under $root (removed now)."
