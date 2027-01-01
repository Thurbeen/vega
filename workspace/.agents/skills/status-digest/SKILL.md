---
name: status-digest
description: One line per Task of everything Mission Control tracks, read from Fleet, and the labels that record order, limits and pending decisions. Load for any status question, at session start and after a clear.
license: MIT
---

# Status digest

Fleet holds Mission Control's state. Read it with this one command, which needs
`jq`, and work from its lines. It lists your workers and your scheduled runs,
and leaves out every Mission Control Task and other VEGAs' Tasks. Do not dump
raw JSON or keep a copy elsewhere.

```sh
fleet list task --json | jq -r 'def clean: tostring | gsub("\\s"; "_"); def replaced: [.[] | select(.kind == "Question") | .id] as $asked | ([.[] | select(.kind == "Artifact")] | group_by(.id)) as $all | ($all | map(max_by(.revision).questions[]?)) as $now | [$all[] | "\(.[0].id)-r" as $name | "\($name)\(max_by(.revision).revision)" as $next | select((max_by(.revision).questions | arrays | index($next)) and ($asked | index($next))) | .[].questions[]? | strings | select(startswith($name) and (ltrimstr($name) | test("^[0-9]+$")))] - $now; (map(select(.metadata.name == env.FLEET_TASK))[0].spec.workspace) as $mc | .[] | select(.spec.workspace != $mc and ((.metadata.labels // {}) | .["gateway.fleet.dev/parent"] // .["vega.fleet.dev/by"] // env.FLEET_TASK) == env.FLEET_TASK) | (.status // {}) as $s | ((.spec.amendments // []) | map(.generation) | max // 0) as $g | [.metadata.name, ($s.phase // "-"), (if .spec.dispatch then empty else "held" end), ((.metadata.labels // {}) | to_entries[] | select((.key | startswith("vega.fleet.dev/")) and .value != "") | "\(.key | ltrimstr("vega.fleet.dev/")):\(.value)"), ((.spec.workspace // [])[] | "ws:\(.)"), (($s.declared // [])[] | select(.kind == "ChangeRequest") | "cr:\(.url)"), ([($s.declared // [])[] | select(.kind == "Question") | .id] - (($s.answered // {}) | keys) - ($s.declared // [] | replaced) | .[] | "ask:\(.)"), (($s.declared // [])[] | select(.kind == "Page") | "page:\(.id)"), ([($s.declared // [])[] | select(.kind == "Artifact")] | group_by(.id)[] | max_by(.revision) | "art:\(.id | clean)@\(.revision | clean),\(.type // "-" | clean),\([.renders[]? | objects | .url | strings | select(. != "")][0] // "-" | clean)"), (($s.threads // {}) | to_entries[] | select(.value.state != "resolved") | "thread:\(.key),\(.value.artifact | clean),\([.value.messages[]?.at | numbers] | last // (now * 1000) | (now - . / 1000) | if . < 3600 then "\(. / 60 | floor)m" elif . < 172800 then "\(. / 3600 | floor)h" else "\(. / 86400 | floor)d" end),\(if .value.state == "open" then "worker" else "user" end)"), ($s.result // empty | if .generation < $g then "amended" else "result:\(.outcome)" end), (($s.conditions // [])[] | select(.type == "NeedsAttention" and .status == "True") | "attention:\(.reason)")] | join("  ")'
```

| Field | Meaning |
| --- | --- |
| `by:` | The VEGA a scheduled run belongs to. The installer puts it on each Mission Control Task too, so no VEGA lists another. A run without it counts for every VEGA. |
| `held` | `dispatch` is false: queued behind `after`, or waiting on the user. |
| `request:` | The request, in the user's words. |
| `after:` | Dispatch this Task when the named one concludes. |
| `limits:` | The user's authorization limits, such as `draft-only no-merge`. |
| `needs:` | A decision waiting on the user. |
| `ws:URL` | A workspace URL; Tasks on one repository may overlap (see task-intake). |
| `ask:ID` | A worker Question not yet answered: `fleet send NAME --answers ID TEXT`. One that a later revision of its plan replaced is left out. |
| `page:ID` | The worker paged: an incident needs a person now. Fleet relays no Page, so tell the user as soon as the digest shows it. |
| `art:ID@REVISION,TYPE,URL` | An Artifact the worker declared: its current revision, its type and its first view, `-` when it has none. Whitespace in a worker's value shows as `_`. task-status finds the Artifact a pasted link views. |
| `thread:t-<n>,ID,AGE,WHO` | A thread on Artifact `ID`, its age since the last message (`m`, `h` or `d`), and who it waits on: `worker` when it is `open`, so never resend it; `user` when it is `replied`. A `resolved` thread is not shown. |
| `cr:URL` | A change the Task declared, so the Task that owns it. |
| `result:` | The worker's claimed outcome; verify it with task-status. |
| `amended` | An amendment waits for the worker's answer; its earlier result no longer counts. |
| `attention:` | A `NeedsAttention` reason; inspect with task-status. |

A user answer for a held Task goes into its labels or a new Task, never only
into this conversation. Labels change no spec or brief. Set or replace one; an
empty value clears it:

```sh
fleet label task NAME "vega.fleet.dev/needs=choose a base branch"
```

Release a held Task only when its `after` Task concluded with a verified
`shipped` result and nothing is needed; any other outcome goes to the user.
`needs=trust` does not hold this release: `vega dispatch` checks trust again.

```sh
fleet get task NAME | jq '.spec.dispatch = true | .metadata.labels |= del(.["vega.fleet.dev/after"], .["vega.fleet.dev/needs"]) | del(.status)' | vega dispatch -
```

A `Concluded` line with no `ask:`, no `thread:` waiting on `worker` and no
`attention:` is finished.
Delete a Task only when the user authorizes cleanup, as task-status explains.
