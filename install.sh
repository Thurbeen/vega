#!/bin/sh
# Install VEGA into a Fleet v3 store as a Task (default `vega`), or take it out.
# Safe to run again: it changes only what is missing.
set -eu

usage() {
	cat <<'EOF'
Usage: ./install.sh [--config PATH] [--harness NAME] [--workers NAME] [--name NAME] [--plans VALUE]
       ./install.sh --uninstall [--config PATH] [--name NAME]

  --config PATH   Fleet config to install into (else FLEET_CONFIG, then
                  Fleet's per-user config, which `fleet init` writes if absent)
  --harness NAME  The coding agent VEGA runs (default: the first one
                  `fleet doctor` finds on PATH). `vega` runs VEGA's own
                  program, which must be on PATH; this adds its harness
                  profile beside the config, and workers run claude, or
                  else the first coding agent found
  --workers NAME  The harness VEGA's workers run (default: as above)
  --name NAME     The Task VEGA runs as (default: vega). Another name
                  installs a second VEGA beside the first, on the same store
  --plans VALUE   What makes the plans of its workers: thurstack, plan-mode,
                  skill:NAME, files:GLOB or none (default: thurstack when the
                  workers have its skills, else none)
  --uninstall     Delete the Task; this checkout and its files stay

To change the agent or the workers' harness, or to go back from VEGA's own
program to a coding agent: --uninstall, then install again with the --harness you want.
EOF
}

die() {
	printf 'install.sh: %s\n' "$*" >&2
	exit 1
}

here=$(cd "$(dirname "$0")" && pwd -P)
config=
harness=
workers=
name=vega
plans=
uninstall=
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
	--workers)
		[ $# -ge 2 ] || die "--workers needs a name"
		workers=$2
		shift 2
		;;
	--workers=*)
		workers=${1#*=}
		shift
		;;
	--name)
		[ $# -ge 2 ] || die "--name needs a Task name"
		name=$2
		shift 2
		;;
	--name=*)
		name=${1#*=}
		shift
		;;
	--plans)
		[ $# -ge 2 ] || die "--plans needs a value"
		plans=$2
		shift 2
		;;
	--plans=*)
		plans=${1#*=}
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

not_a_name() {
	die "'$name' is not a Fleet Task name: use 1-253 lowercase letters, digits, '-' or '.', starting and ending with a letter or digit"
}
case $name in
'' | *[!abcdefghijklmnopqrstuvwxyz0123456789.-]* | [.-]* | *[.-]) not_a_name ;;
esac
[ ${#name} -le 253 ] || not_a_name

not_a_planner() {
	die "--plans takes thurstack, plan-mode, skill:NAME, files:GLOB inside the repository, or none, not '$plans'"
}
case $plans in
*"
"*) not_a_planner ;;
esac
case /${plans#*:}/ in
*/../*) not_a_planner ;;
esac
[ -z "$plans" ] || printf '%s\n' "$plans" | LC_ALL=C grep -Eqx \
	'thurstack|plan-mode|none|skill:[A-Za-z0-9._:/-]+|files:[A-Za-z0-9._*?-][A-Za-z0-9._/*?-]*' ||
	not_a_planner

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
	vega=$(fleet --config "$config" get task "$name" 2>&1) && return 0 || rc=$?
	[ "$rc" -eq 3 ] && return 1
	die "$vega"
}

if [ -n "$uninstall" ]; then
	if [ ! -f "$config" ] || ! get_vega; then
		echo "VEGA is not installed in $config as the Task $name."
		exit 0
	fi
	fleet --config "$config" delete task "$name" >/dev/null
	echo "Removing the Task $name from $config."
	echo "fleet up releases its session once its agent is at rest: finish or exit it in thurbox."
	echo "Its worker Tasks keep running; this checkout stays."
	exit 0
fi

if [ "$harness" = vega ]; then
	[ "$(uname -s)" != Darwin ] ||
		die "VEGA's own program does not support macOS yet: it is released for Linux and Windows. Nothing was changed. Run this without --harness vega to keep a coding agent as VEGA"
	command -v vega >/dev/null 2>&1 ||
		die "vega is not on PATH: download it for your system from
  https://github.com/Thurbeen/vega/releases
or build it here with cargo build --release -p vega, put it on PATH and run this again"
fi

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
known=$(fleet --config "$config" version --json 2>/dev/null) || known=$version
need_harness() {
	[ "$1" = vega ] || printf '%s' "$known" | jq -e --arg h "$1" '.harnesses | index($h)' >/dev/null ||
		die "Fleet has no harness '$1'; it knows: $(printf '%s' "$known" | jq -r '.harnesses | join(", ")')"
	missing=$(printf '%s' "$doctor" | jq -r --arg h "$1" 'first(.checks[]
		| select(.area == "harness" and .name == $h and .level != "ok")
		| "\(.detail)\(if .hint then ": \(.hint)" else "" end)") // empty' 2>/dev/null) || true
	[ -z "$missing" ] || die "harness $1: $missing"
}
need_harness "$harness"
serves=
if [ "$harness" = vega ] ||
	grep -Eqs '^[[:space:]]*program[[:space:]]*=[[:space:]]*"([^"]*/)?vega"' "$(dirname "$config")/harnesses/$harness.toml"; then
	serves=true
fi
[ "$workers" != vega ] || die "workers never run vega: name a coding agent's harness"
told=$workers
[ -z "$told" ] || need_harness "$told"
[ -n "$told" ] || workers=$harness
profile=
profiled=
if [ "$harness" = vega ]; then
	[ -n "$told" ] || workers=$(printf '%s' "$doctor" | jq -r '[.checks[]
		| select(.area == "harness" and .level == "ok" and .name != "vega") | .name]
		| if index("claude") then "claude" else (.[0] // empty) end' 2>/dev/null) || true
	[ -n "$workers" ] ||
		die "no coding agent found on PATH for VEGA's workers: install and log in to one"
	profile=$(dirname "$config")/harnesses/vega.toml
	if [ -f "$profile" ] && ! cmp -s "$here/crates/vega/harness/vega.toml" "$profile"; then
		die "$profile is not this checkout's crates/vega/harness/vega.toml: copy that file over it, or remove it, and run this again"
	fi
fi

workers_file=$(dirname "$config")/harnesses/$workers.toml
profile_says() {
	sed -n "/^[[:space:]]*#/d; s/^/ /; s/.*[{,[:space:]\"']$1[\"']*[[:space:]]*=[[:space:]]*[\"']\([^\"']*\)[\"'].*/\1/p" \
		"$workers_file" 2>/dev/null | head -n 1
}
agent_folder=$(profile_says CLAUDE_CONFIG_DIR)
if [ -z "$agent_folder" ]; then
	agent_folder=$HOME/.agents
	case $workers:$(profile_says program) in
	claude:* | *:claude | *[/\\]claude | *[/\\]claude.exe) agent_folder=$HOME/.claude ;;
	esac
fi
default_plans=none
proposed=
if [ -f "$agent_folder/skills/thurstack/SKILL.md" ] && [ -f "$agent_folder/skills/fleet-worker/SKILL.md" ]; then
	default_plans=thurstack
	proposed=thurstack
else
	for file in "$agent_folder"/skills/*/SKILL.md "$agent_folder"/commands/*.md; do
		[ -f "$file" ] || continue
		planner=${file%/SKILL.md}
		planner=${planner##*/}
		planner=${planner%.md}
		if printf '%s\n' "$planner" | LC_ALL=C grep -Eqx '[A-Za-z0-9._-]+' &&
			printf '%s\n' "$planner" | LC_ALL=C grep -Eqi '(^|[._-])(plans?|planner|planning|specs?)([._-]|$)'; then
			proposed=skill:$planner
			break
		fi
	done
fi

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
manifest=$(jq -c --arg name "$name" --arg h "$harness" --arg ws "$workspace" --arg cfg "$config" \
	--arg serves "$serves" --arg plans "${plans:-$default_plans}" --arg workers "$([ "$harness" = "$workers" ] || printf '%s' "$workers")" \
	'.metadata.name = $name | .metadata.labels["vega.fleet.dev/by"] = $name | .metadata.labels["vega.fleet.dev/plans-with"] = $plans | .spec.harness = $h | .spec.workspace = [$ws] | .spec.env = {FLEET_CONFIG: $cfg}
	| if $workers != "" then .spec.env.VEGA_WORKER_HARNESS = $workers else . end
	| if $serves != "" then .spec.keepAlive = true else . end' \
	"$here/tasks/vega.json")

add_profile() {
	if [ -z "$profile" ] || [ -f "$profile" ]; then return 0; fi
	mkdir -p "$(dirname "$profile")"
	cp "$here/crates/vega/harness/vega.toml" "$profile"
	if ! fleet --config "$config" version --json 2>/dev/null |
		jq -e '.harnesses | index("vega")' >/dev/null; then
		rm -f "$profile"
		die "this Fleet does not take VEGA's harness profile: update Fleet (see README.md)"
	fi
	profiled=$profile
}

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
  Open the session $name in thurbox, let it finish or exit its agent."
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
	add_profile
	if ! printf '%s' "$vega" | jq -e --arg name "$name" --arg serves "$serves" \
		'.spec.dispatch and .metadata.labels["vega.fleet.dev/by"] == $name
			and ($serves == "" or .spec.keepAlive == true)' >/dev/null; then
		printf '%s' "$vega" | jq --arg name "$name" --arg serves "$serves" \
			'.spec.dispatch = true | .metadata.labels["vega.fleet.dev/by"] = $name
			| if $serves != "" then .spec.keepAlive = true else . end | del(.status)' |
			fleet --config "$config" apply -f - >/dev/null
	fi
	kept_plans=$(printf '%s' "$vega" | jq -r '.metadata.labels["vega.fleet.dev/plans-with"] // ""')
	if [ -n "$plans" ] || [ -z "$kept_plans" ]; then
		plans=${plans:-$default_plans}
		fleet --config "$config" label task "$name" "vega.fleet.dev/plans-with=$plans" >/dev/null
	else
		plans=$kept_plans
	fi
	echo "VEGA is already installed in $config."
else
	add_profile
	if ! printf '%s' "$manifest" | fleet --config "$config" apply -f - --create-only >/dev/null; then
		[ -z "$profiled" ] || rm -f "$profiled"
		exit 1
	fi
	echo "Installed VEGA in $config: the Task $name runs $harness in $here/workspace."
	[ "$harness" = "$workers" ] || echo "Its workers run $workers."
fi
plans=${plans:-$default_plans}
if [ "$plans" = thurstack ] && [ "$default_plans" != thurstack ]; then
	echo "Plans: thurstack, once its skills are in $agent_folder/skills."
elif [ "$plans" != none ]; then
	echo "Plans: $plans."
elif [ -n "$proposed" ]; then
	echo "Plans: none, so your agent plans as it does. To use $proposed: fleet --config '$config' label task $name 'vega.fleet.dev/plans-with=$proposed'"
else
	echo "Plans: none, so your agent plans as it does."
fi
[ -z "$added" ] || echo "Added forge hosts to the config:$added."
[ -z "$profiled" ] || echo "Added the harness profile $profiled."

echo
echo "Talk to VEGA:"
[ -z "$named" ] || echo "  export FLEET_CONFIG='$config'"
[ -z "$serves" ] || echo "  the file window-url in VEGA's home holds the address its window reads"
echo "  thurbox                       # VEGA is the session $name"
echo "  fleet send $name \"MESSAGE\"     # or queue a message for it"
if fleet_up_runs; then
	[ -z "$added" ] || echo "Restart fleet up to follow changes on the new forge hosts."
else
	echo "Fleet is not running: thurbox starts it, or run fleet up."
fi
