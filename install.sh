#!/bin/sh
# Install VEGA into a Fleet v3 store as the Task `vega`, or take it out.
# Safe to run again: it changes only what is missing.
set -eu

usage() {
	cat <<'EOF'
Usage: ./install.sh [--config PATH] [--harness NAME] [--focus-screen]
       ./install.sh --uninstall [--config PATH]

  --config PATH   Fleet config to install into (else FLEET_CONFIG, then
                  Fleet's per-user config, which `fleet init` writes if absent)
  --harness NAME  The coding agent VEGA runs (default: the first one
                  `fleet doctor` finds on PATH)
  --focus-screen  Also install the focus screen, a Claude Code mod, for VEGA's
                  workspace folder only
  --uninstall     Delete the Task `vega` and remove the focus screen; this
                  checkout and its files stay
EOF
}

die() {
	printf 'install.sh: %s\n' "$*" >&2
	exit 1
}

here=$(cd "$(dirname "$0")" && pwd -P)
config=
harness=
uninstall=
focus_screen=
while [ $# -gt 0 ]; do
	case $1 in
	--config)
		[ $# -ge 2 ] || die "--config needs a path"
		config=$2
		shift 2
		;;
	--config=*)
		config=${1#*=}
		shift
		;;
	--harness)
		[ $# -ge 2 ] || die "--harness needs a name"
		harness=$2
		shift 2
		;;
	--harness=*)
		harness=${1#*=}
		shift
		;;
	--focus-screen)
		focus_screen=1
		shift
		;;
	--uninstall)
		uninstall=1
		shift
		;;
	-h | --help)
		usage
		exit 0
		;;
	*)
		usage >&2
		exit 2
		;;
	esac
done

command -v fleet >/dev/null 2>&1 ||
	die "fleet is not on PATH: install Fleet v3 first (see README.md)"
command -v jq >/dev/null 2>&1 ||
	die "jq is not on PATH: install jq; VEGA's skills use it too"

version=$(fleet version --json 2>/dev/null) || die "fleet version --json failed: install Fleet v3"
printf '%s' "$version" | jq -e '(.runtimeProtocol // 0) >= 2
	and ((.apiVersions // []) | index("fleet/v1alpha1"))
	and ((.kinds // []) | index("Task"))' >/dev/null 2>&1 ||
	die "$(command -v fleet) is not Fleet v3 ($(printf '%s' "$version" | jq -r '.version // "unknown"' 2>/dev/null)): install Fleet v3 (see README.md)"

# Fleet's own selection: --config, then FLEET_CONFIG, then the per-user file.
named=${config:-${FLEET_CONFIG:-}}
if [ -n "$named" ]; then
	config=$named
elif [ -n "${XDG_CONFIG_HOME:-}" ]; then
	config=$XDG_CONFIG_HOME/fleet/config.toml
else
	config=$HOME/.config/fleet/config.toml
fi
case $config in
/*) ;;
*) config=$PWD/$config ;;
esac

get_vega() {
	vega=$(fleet --config "$config" get task vega 2>&1) && return 0 || rc=$?
	[ "$rc" -eq 3 ] && return 1
	die "$vega"
}

focus_screen_settings=$here/workspace/.claude/settings.local.json

in_workspace() {
	(cd "$here/workspace" && "$@" 2>&1)
}

remove_focus_screen() {
	if ! command -v claude >/dev/null 2>&1; then
		! grep -qs '"vega-focus@vega"' "$focus_screen_settings" ||
			echo "The focus screen stays: claude is not on PATH. README.md has the commands that remove it."
		return 0
	fi
	if grep -qs '"vega-focus@vega"' "$focus_screen_settings"; then
		if removed=$(in_workspace claude plugin uninstall vega-focus@vega --scope local); then
			echo "Removed the focus screen."
		else
			echo "warning: $focus_screen_settings still names the focus screen: $removed" >&2
		fi
	fi
	listed=$(claude plugin marketplace list --json 2>/dev/null |
		jq -r '.[] | select(.name == "vega") | .path // empty' 2>/dev/null) || true
	[ "$listed" = "$here" ] || return 0
	removed=$(in_workspace claude plugin marketplace remove vega) ||
		echo "warning: the marketplace vega stays in Claude Code: $removed" >&2
}

if [ -n "$uninstall" ]; then
	remove_focus_screen
	if [ ! -f "$config" ] || ! get_vega; then
		echo "VEGA is not installed in $config."
		exit 0
	fi
	fleet --config "$config" delete task vega >/dev/null
	echo "Removing the Task vega from $config."
	echo "fleet up releases its session once its agent is at rest: finish or exit it in thurbox."
	echo "Its worker Tasks keep running; this checkout stays."
	exit 0
fi

need_thurstack() {
	for skill in thurstack fleet-worker; do
		[ -f "$1/$skill/SKILL.md" ] ||
			die "thurstack is not installed in $1: every worker runs it. Run
  npx skills add Thurbeen/thurstack --global --skill '*' --agent universal claude-code --yes
then tell your agent \"Set up thurstack.\" and run this again"
	done
}
need_thurstack "$HOME/.agents/skills"

if [ -n "$named" ]; then
	init=$(fleet --config "$config" init 2>&1) || die "$init"
else
	init=$(fleet init 2>&1) || die "$init"
fi

doctor=$(fleet --config "$config" doctor --json 2>/dev/null) || true
if [ -z "$harness" ]; then
	harness=$(printf '%s' "$doctor" | jq -r 'first(.checks[]
		| select(.area == "harness" and .level == "ok") | .name) // empty' 2>/dev/null) || true
	[ -n "$harness" ] ||
		die "no coding agent found on PATH: install and log in to one, or pass --harness"
fi
printf '%s' "$version" | jq -e --arg h "$harness" '.harnesses | index($h)' >/dev/null ||
	die "Fleet has no harness '$harness'; it knows: $(printf '%s' "$version" | jq -r '.harnesses | join(", ")')"
missing=$(printf '%s' "$doctor" | jq -r --arg h "$harness" 'first(.checks[]
	| select(.area == "harness" and .name == $h and .level != "ok")
	| "\(.detail)\(if .hint then ": \(.hint)" else "" end)") // empty' 2>/dev/null) || true
[ -z "$missing" ] || die "harness $harness: $missing"
[ "$harness" != claude ] || need_thurstack "$HOME/.claude/skills"
[ -z "$focus_screen" ] || [ "$harness" = claude ] ||
	die "--focus-screen is a Claude Code mod: VEGA runs $harness here"

added=
if ! grep -Eq '^[[:space:]]*(\[forge\.hosts|hosts[[:space:]]*=|forge\.hosts)' "$config"; then
	hosts=
	for entry in github.com:github:gh gitlab.com:gitlab:glab; do
		cli=${entry##*:}
		host=${entry%%:*}
		kind=${entry#*:}
		kind=${kind%:*}
		if command -v "$cli" >/dev/null 2>&1; then
			hosts="$hosts\"$host\" = { kind = \"$kind\", cli = \"$cli\" }
"
			added="$added $host"
		fi
	done
	if [ -n "$hosts" ]; then
		candidate=$(mktemp "$config.vega.XXXXXX")
		cp "$config" "$candidate"
		printf '\n[forge.hosts]\n%s' "$hosts" >>"$candidate"
		if check=$(fleet --config "$candidate" list task --json 2>&1 >/dev/null); then
			mv "$candidate" "$config"
		else
			rm -f "$candidate"
			die "adding [forge.hosts] to $config failed: $check"
		fi
	fi
fi

workspace=$(jq -rn --arg p "$here/workspace" '"file://" + ($p | split("/") | map(@uri) | join("/"))')
manifest=$(jq -c --arg h "$harness" --arg ws "$workspace" --arg cfg "$config" \
	'.spec.harness = $h | .spec.workspace = [$ws] | .spec.env = {FLEET_CONFIG: $cfg}' \
	"$here/tasks/vega.json")

fleet_up_runs() {
	[ "$(fleet --config "$config" version --json | jq -r '.manager.held')" = true ]
}

if get_vega; then
	if ! printf '%s' "$vega" | jq -e '.metadata.deletionTimestamp == null' >/dev/null; then
		released=$(printf '%s' "$vega" | jq -r 'first(.status.conditions[]?
			| select(.type == "Released" and .message)) | "\(.reason)\t\(.message)"')
		reason=${released%%"	"*}
		waits_for=${released#*"	"}
		[ -n "$released" ] || waits_for="fleet up has not released its session yet"
		why="VEGA is still being removed from $config: $waits_for."
		[ "$reason" != SessionBusy ] ||
			why="$why
  Open the session vega in thurbox, let it finish or exit its agent."
		fleet_up_runs ||
			why="$why
  fleet up is not running: start it, or thurbox, so it can release the session."
		die "$why
  Then run ./install.sh again."
	fi
	differs=$(printf '%s' "$vega" | jq -r --argjson want "$manifest" '
		def show: if . == null then "none"
			elif type == "array" then join(", ")
			elif type == "object" then to_entries | map("\(.key)=\(.value)") | join(" ")
			else tostring end;
		("harness", "workspace", "env") as $k | select(.spec[$k] != $want.spec[$k])
		| "  \($k): \(.spec[$k] | show), this run wants \($want.spec[$k] | show)"')
	[ -z "$differs" ] ||
		die "VEGA is already installed with another setup:
$differs
  Run ./install.sh --uninstall first to replace it."
	if ! printf '%s' "$vega" | jq -e '.spec.dispatch' >/dev/null; then
		printf '%s' "$vega" | jq '.spec.dispatch = true | del(.status)' |
			fleet --config "$config" apply -f - >/dev/null
	fi
	echo "VEGA is already installed in $config."
else
	printf '%s' "$manifest" | fleet --config "$config" apply -f - --create-only >/dev/null
	echo "Installed VEGA in $config: the Task vega runs $harness in $here/workspace."
fi
[ -z "$added" ] || echo "Added forge hosts to the config:$added."
if [ -n "$focus_screen" ]; then
	installed=$(in_workspace claude plugin marketplace add "$here" &&
		in_workspace claude plugin install vega-focus@vega --scope local) ||
		die "installing the focus screen failed: $installed"
	echo "$installed"
	echo "Installed the focus screen for $here/workspace."
	echo "A running VEGA shows it after: fleet restart vega"
fi

echo
echo "Talk to VEGA:"
[ -z "$named" ] || echo "  export FLEET_CONFIG='$config'"
echo "  thurbox                       # VEGA is the session vega"
echo "  fleet send vega \"MESSAGE\"     # or queue a message for it"
if fleet_up_runs; then
	[ -z "$added" ] || echo "Restart fleet up to follow changes on the new forge hosts."
else
	echo "Fleet is not running: thurbox starts it, or run fleet up."
fi
