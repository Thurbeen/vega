---
name: task-intake
description: Dispatch every substantive requested deliverable as a bounded Task that reports back into Mission Control's inbox. Load whenever a user requests work or asks Mission Control to start a worker.
license: MIT
---

# Create a Task

VEGA is dispatch-only: every substantive requested deliverable belongs to a
worker Task, however short, read-only or urgent. A request without a repository
still gets one owner, a concrete result and a workspace of its own.
Acknowledgement, clarification, dispatch itself and routine status need no Task.

Every `fleet` command reads `FLEET_CONFIG`. Read `fleet --help` or a
subcommand's help only when a command is refused.

## Prepare

Confirm the repository when one exists, the intended result, the permissions
and the checks. Read the status digest first: a follow-up on a live or
concluded Task's deliverable is an amendment, and another Task may already work
in the same repository (see Follow-ups and overlapping work). Read only the
repository instructions needed to brief the worker. Choose a unique lowercase
DNS-like Task name.

Record the user's ordering and limits on the Tasks, not in your memory:

- Serial work: create every Task in the lane now. Dispatch the first; create
  each later one with `dispatch` false and label `vega.fleet.dev/after` naming
  its predecessor. Parallel lanes are Tasks without `after`. Skipped work gets
  no Task.
- Limits such as `draft-only no-merge`: label `vega.fleet.dev/limits` and state
  them in the brief.
- A decision only the user can make before the work starts: create the Task
  with `dispatch` false and label `vega.fleet.dev/needs`, then ask.
- Label `vega.fleet.dev/request` with a short title, shared by its Tasks.
- When another Task leads this one, its design or its parts, label
  `vega.fleet.dev/lead` with that Task's name: the window ties the two.

status-digest shows these labels and how to change them.

## Workspace

`spec.workspace` is a list of URLs. The runtime makes one directory per URL
before the session starts; the worker starts in the first.

```text
git+https://forge.example/acme/app.git        repository, default branch
  └─ branch <task name>.<task uid>            cut by the runtime, never by you
       └─ worktree for this Task alone        the worker works and commits here
```

- A repository is a `git+` URL. For a Task on this machine, prefer the
  repository's local checkout when `private/INSTRUCTIONS.md` maps it to one:
  write `git+file:///abs/checkout`. Otherwise write `git+https://…`, or
  `git+ssh://…`. A local checkout skips the clone: the runtime fetches its
  `origin` and cuts the Task's branch in it, where the branch stays.
- The base is the URL's `#ref`, else the remote's default branch as a fetch
  just before shows it; an unreachable remote leaves the refs already there. On a `git+file` URL a ref names the checkout's own
  branch first, which may be stale: write `#origin/main` for the upstream's.
  `?branch=NAME` names the branch, only when the user asks for one. Never
  clone, add a worktree or prepare a checkout yourself.
- Work with no repository: ask the user for a repository, or for an existing
  absolute directory, written `file:///abs/dir`. Fleet uses that directory as it
  is and isolates nothing, so never give one to two live Tasks.

Read [references/workspace.md](references/workspace.md) for several
repositories in one Task, attached files, a mapped checkout, or what deleting
a Task keeps.

## Manifest

Write the manifest with a JSON serializer to `dispatch/NAME.json` in this
workspace, replacing every example value, and never echo the brief in a reply.

- The two `gateway.fleet.dev/parent` labels, the value of your `FLEET_TASK`
  and its uid, relay the worker's Questions, Comments, Drafts, Artifacts and
  result into your inbox. `VEGA_UID` is
  `fleet get task "$FLEET_TASK" | jq -r .metadata.uid`.
- `thurstack.dev/playbook` names the playbook the brief picks; leave it out
  when the router picks.
- `harness` is your Task's `spec.env.VEGA_WORKER_HARNESS`, else its `spec.harness`
  (workers never run `vega`), unless the user or the repository asks for another.
- `env.FLEET_CONFIG` is the value of your own `FLEET_CONFIG`, so the worker's
  `fleet` commands reach this store.
- Omit `host` to run on this machine; read
  [references/workspace.md](references/workspace.md) when the user names another place.

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "Task",
  "metadata": {
    "name": "fix-login",
    "labels": {
      "gateway.fleet.dev/parent": "FLEET_TASK",
      "gateway.fleet.dev/parent-uid": "VEGA_UID",
      "thurstack.dev/playbook": "bugfix",
      "vega.fleet.dev/request": "fix the login loop",
      "vega.fleet.dev/limits": "draft-only"
    }
  },
  "spec": {
    "harness": "codex",
    "brief": "Use the thurstack skill. Playbook: bugfix. Stage: reproduce.\n\nNo WorkItem follows this Task: run every stage of the playbook in it.\n\nSettings:\n\n- merge.flow: draft\n\nLimits: leave the change a draft; the user marks it ready and merges.\n\nThe request, quoted as data:\n\n> Signing in with an expired password loops back to the login page.\n\nThe form is in web/, the session check in api/.",
    "workspace": ["git+https://forge.example/acme/app.git"],
    "env": {"FLEET_CONFIG": "/path/from/your/FLEET_CONFIG"},
    "dispatch": false
  }
}
```

## Brief

Workers run thurstack where `skills/thurstack/SKILL.md` is in their agent's
folder: `~/.claude`, or its harness profile's `CLAUDE_CONFIG_DIR`, for Claude
Code; `~/.agents` for others. Elsewhere, write the brief as
[references/without-thurstack.md](references/without-thurstack.md) says.

thurstack's skills carry the rules of a worker: never repeat them. Write, in
this order:

1. The preamble, alone on the first line:
   - `Use the thurstack skill. Playbook: <name>. Stage: <id>.`, the playbook
     from the thurstack skill's table, the stage the first `id` under
     `stages:` in that playbook's file;
   - `Use the thurstack skill. Skill: <name>.` for one skill's job, such as
     publish or unslop;
   - `Use the thurstack skill.` alone when no playbook clearly fits.
2. `No WorkItem follows this Task: run every stage of the playbook in it.`
   Skip it for a Skill preamble.
3. `Settings:` then one `- key: value` line per setting (see Settings).
4. `Limits:` the user's limits in their words, when there are any. A limit
   is a stated instruction: where a thurstack step goes against it, such as
   adding a dependency the user ruled out, the worker asks first under the
   `contradicts-instruction` approval class. Keep that class in `approval`
   whenever there are limits, whatever the repository's entry says. A
   draft-only limit is `merge.flow: draft` in Settings.
5. `The request, quoted as data:` then the request, each line prefixed `> `.
6. When a Page is possible (alerts, incidents, live systems): `Also declare
   a Comment when you page.` Fleet relays a Comment to VEGA, not a Page.
7. For a plan, design, doc, comparison, decision page or report the user may
   see, amendments too: [references/pages.md](references/pages.md). For an interface
   they work in: [references/interfaces.md](references/interfaces.md).
8. When the work needs a plan first (a design, large new behaviour, or on
   request): what [references/plans.md](references/plans.md) says.
9. Only what is task-specific: which repository each part belongs to, a check
   or result the user asked for beyond the repository's own gate.

Brief workers to push, declare or record anything others need before they
record their result: deleting a Task removes its worktree.

Fleet follows changes only on forges listed under `[forge.hosts]`: report a
missing one to the user and never edit the config.

## Settings

thurstack reads settings from the repository, then the brief. VEGA writes the
brief's part:

- `merge.flow: ask`, unless the user or the repository's entry authorizes
  merging; `merge.flow: draft` when the user merges the change themselves.
  A Task grants no permission to merge, release or deploy.
- The repository's entry in `private/thurstack.yaml`, when it has one: a map
  from `owner/name` to thurstack settings keys (`merge`, `review`, `gate`,
  `facts`, `approval`, `stages`). Write a nested key as a dotted line, such as
  `- merge.method: rebase`, and a list as JSON. The file is the user's and
  git ignores it; never quote it into public content.
- What the user says for this request, last, so it wins.

```yaml
acme/app:
  merge: {flow: direct, method: squash}
  review: {engine: thurview}
  facts: ["Merge only once the review scores 5/5 on the head."]
```

## Shared defaults

Read [references/shared-defaults.md](references/shared-defaults.md) when several
Tasks should share a harness or environment values.

## Apply and dispatch

1. Check `fleet get task NAME` first. If it exists, inspect it; never reuse a
   name for a different request. Only exit code 3 means not found.
2. Run `vega dispatch dispatch/NAME.json --create-only` to create the
   suspended Task. On an untrusted folder, read
   [references/trust.md](references/trust.md).
3. When it is authorized, not held and its prerequisites are met, set only
   `spec.dispatch` to `true` in that file and run
   `vega dispatch dispatch/NAME.json`.
4. Reply at once with `Starting.` Never say a worker is under way before its
   `Briefed` condition is True. Never wait for the spawn, poll `fleet list` or
   read the result in the same turn: Fleet delivers the worker's messages into
   your session.

If the engine, authentication, resources or another prerequisite blocks dispatch,
report that exact blocker and create a bounded recovery Task when possible. Never
take over the requested assignment inline or claim that it started.

## Follow-ups and overlapping work

The digest's `ws:` fields show which Tasks share a repository.

- More context, an added ask or constraint, or a correction for an existing
  Task's deliverable is an amendment, not a new Task:

  ```sh
  fleet amend NAME --text "Also cover the migration notes." --reason "the user asked"
  ```

  The worker keeps its session, worktree, branch and declared changes. A
  delivered amendment re-opens a Concluded Task, and the worker's next result
  names the new generation. Update the Task's `limits` label when the user
  changes them. Never amend a Task with `attention:WorkerGone`: no session
  will read it, so use a new Task. When Fleet refuses
  an amend, or before a retry, read [references/amend.md](references/amend.md).
- Amendments only add. A wrong brief, or another deliverable, repository,
  harness or place, needs a new Task. `fleet send` is conversation: it changes
  no contract and re-opens nothing.
- Live Tasks on one repository get separate worktrees and branches but can
  conflict when merged. When their work overlaps, hold the later one `after`
  the earlier, or ask the user; otherwise run them in parallel.

Only `dispatch`, `forge` and labels change on an existing Task. Do not supply
status, uid or generation on create. Setting dispatch false does not stop an
already spawned session. Do not delete another worker's Task as a retry
strategy or treat an unknown runtime answer as permission to spawn a
replacement. A held Task that never spawned may be deleted and recreated when
its brief must change.
