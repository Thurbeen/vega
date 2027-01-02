#!/usr/bin/env bash
set -euo pipefail

usage="usage: vega-on-macos.sh <version> <directory of its archive> <directory for screenshots>"
version="${1:?$usage}"
packed=$(cd "${2:?$usage}" && pwd)
mkdir -p "${3:?$usage}"
shots=$(cd "$3" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
newer="$version.1"
target=aarch64-apple-darwin
site=$(mktemp -d)
port=18590
export VEGA_RELEASES="http://127.0.0.1:$port/releases"
export PATH="$HOME/.local/bin:$PATH"
folder="$HOME/.local/share/vega"
address="$HOME/.config/vega/window-url"

release() {
	local files="$site/releases/download/$1"
	mkdir -p "$files"
	tar -C "$site" -xzf "$packed/vega-$version-$target.tar.gz"
	echo "$1" >>"$site/vega-$version-$target/workspace/RELEASED"
	tar -C "$site" -czf "$files/vega-$1-$target.tar.gz" "vega-$version-$target"
	rm -rf "$site/vega-$version-$target"
	(cd "$files" && shasum -a 256 "vega-$1-$target.tar.gz" >"vega-$1-sha256sums.txt")
	echo "<link href=\"https://example.test/releases/tag/$1\"/>" >"$site/releases.atom"
}

window() {
	osascript -l JavaScript - "$@" <<'JXA'
function run([deed, name]) {
	const app = Application("System Events").processes.byName("vega-window");
	const named = (part) => [part.title(), part.description(), part.value()].filter((said) => typeof said === "string");
	const parts = app.windows[0].entireContents();
	if (deed === "says") return parts.flatMap(named).join(" | ");
	const button = parts.find((part) => part.role() === "AXButton" && named(part).some((said) => said.includes(name)));
	button.actions["AXPress"].perform();
}
JXA
}

shot() { screencapture -x "$shots/$1.png"; }

until_true() {
	local what=$1 deadline=$((SECONDS + 90))
	shift
	until "$@" >/dev/null 2>&1; do
		if [ "$SECONDS" -ge "$deadline" ]; then
			echo "FAIL  $what" >&2
			shot failed
			echo "the window says: $(window says 2>&1)" >&2
			pgrep -fl 'vega|fleet' >&2 || true
			state | jq -c . >&2 || true
			exit 1
		fi
		sleep 1
	done
	echo "ok    $what"
}

state() { curl -fsS --max-time 10 "$(cat "$address")state"; }
window_says() { [[ $(window says) == *"$1"* ]]; }
is_gone() { ! "$@"; }
task_says() { fleet get task "$1" | jq -e "$2"; }
paste_the_line() { sh <"$root/get.sh"; }
close_the_window() {
	pkill -x vega-window
	until_true "vega start ends with its window" is_gone pgrep -f 'vega start'
}

mkdir -p "$site"
release "$version"
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$site" >/dev/null 2>&1 &
server=$!
trap 'kill "$server"; rm -rf "$site"' EXIT
until_true "a release is served" curl -fsS "$VEGA_RELEASES.atom"

echo "== the pasted line on a Mac without a VEGA"
paste_the_line
until_true "the window shows the first screen" window_says "Set up"
shot first-screen
close_the_window

echo "== setup, up to the sign-in"
vega setup --yes || true
vega setup || true
fleet service status
launchctl print "gui/$(id -u)" | grep -i fleet

echo "== a VEGA with a stand-in for the agent"
[ -n "$(fleet get task vega 2>/dev/null)" ] || "$folder/install.sh" --harness vega
sed -i '' 's/args = \["serve"\]/args = ["--agent", "stand-in", "serve"]/' "$HOME/.config/fleet/harnesses/vega.toml"
fleet service restart
until_true "Fleet restarts VEGA with it" fleet restart vega
paste_the_line
until_true "the window shows the conversation" window_says "Understood."
shot conversation

cat >"$site/worker.sh" <<'WORKER'
#!/usr/bin/env bash
fleet signal idle '{"session_id":"worker-1"}'
while IFS= read -r line; do
	fleet signal prompt "$(jq -cn --arg p "$line" '{prompt:$p,session_id:"worker-1"}')"
	fleet signal idle '{"session_id":"worker-1"}'
done
WORKER
chmod +x "$site/worker.sh"
printf 'name = "worker"\nprogram = "%s/worker.sh"\nauthority = "full"\n[launch]\nargs = []\n[payload]\nprompt = ["prompt"]\nconversation = ["session_id"]\n' "$site" >"$HOME/.config/fleet/harnesses/worker.toml"
jq -n --arg uid "$(fleet get task vega | jq -r .metadata.uid)" '{apiVersion: "fleet/v1alpha1", kind: "Task",
	metadata: {name: "berths", labels: {"gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": $uid}},
	spec: {harness: "worker", brief: "Choose a berth.", workspace: [], dispatch: true}}' | fleet apply -f -
until_true "a worker runs in tmux" task_says berths '.status.session.key'
cat >"$site/question.md" <<'QUESTION'
Which berth takes the grain ship tonight?

```decisions
[{"id": "berth", "question": "Which berth takes the grain ship tonight?",
  "options": [{"key": "A", "label": "The quay wall", "then": "The crane unloads it."},
              {"key": "B", "label": "The outer mole", "then": "Lighters carry the grain in."}],
  "recommend": "A", "reason": "The crane reaches every hold."}]
```
QUESTION
FLEET_TASK=berths fleet declare berths --json "$(jq -n --rawfile text "$site/question.md" '{kind: "Question", id: "berth", text: $text}')"
until_true "its question is a card in the window" window_says "The quay wall"
shot card
window press "The quay wall"
until_true "the press in the window answers the worker" task_says berths '.status.answered | tostring | contains("berth")'

echo "== a newer release over the VEGA that runs"
before=$(cat "$address")
release "$newer"
paste_the_line
until_true "the files are the newer ones" grep -q "$newer" "$folder/workspace/RELEASED"
[ "$before" != "$(cat "$address")" ]
until_true "the window follows the new VEGA" window_says "Understood."
shot updated
pkill -x vega-window

echo "== vega remove"
fleet delete task berths
vega remove --yes
[ ! -e "$folder" ] && [ ! -e "$HOME/.local/bin/vega" ] && [ ! -e "$address" ]
fleet service status
echo "All checks passed."
