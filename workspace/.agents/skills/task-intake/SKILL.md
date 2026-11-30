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
- Label `vega.fleet.dev/request` with the request in a few words.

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
- A mapped checkout has a working tree and its `origin` is the repository on
  the forge; a bare or missing one falls back to `git+https`. Its path stays in
  the manifest: never put it in public content.
- Several URLs give one directory each under the same Task. Say in the brief
  which repository each part of the work belongs to.
- Work with no repository: ask the user for a repository, or for an existing
  absolute directory, written `file:///abs/dir`. Fleet uses that directory as it
  is and isolates nothing, so never give one to two live Tasks.
- Deleting the Task removes its worktree. The branch stays, and uncommitted
  work goes to `refs/fleet/preserved/<key>/<name>` in the repository. Brief
  workers to push, declare or record anything others need before they record
  their result.

A Task waiting with `WorkspaceUnsupported` named a URL its runtime cannot make:
fix the URL in a new Task.

## Manifest

Write the manifest with a JSON serializer to `dispatch/NAME.json` in this
workspace, replacing every example value, and never echo the brief in a reply.
The file is only input to `fleet apply`, which reads JSON; Fleet keeps the
Task, so the file is safe to delete.

- The two `gateway.fleet.dev/parent` labels make Fleet relay the worker's
  Questions, Comments, Drafts and result into VEGA's own inbox, which is how
  Mission Control hears back without waiting. `VEGA_UID` is
  `fleet get task vega | jq -r .metadata.uid`.
- `thurstack.dev/playbook` names the playbook the brief picks; leave it out
  when the router picks.
- `harness` is Task `vega`'s `spec.harness` unless the user or the repository
  asks for another.
- `env.FLEET_CONFIG` is the value of your own `FLEET_CONFIG`, so the worker's
  `fleet` commands reach this store.
- Omit `host` to run on this machine. Another place is `<runtime>/<place>`,
  from `fleet runtime places`, only when the user asks for it.

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "Task",
  "metadata": {
    "name": "fix-login",
    "labels": {
      "gateway.fleet.dev/parent": "vega",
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

Every worker runs thurstack: its router picks up the brief, and its
fleet-worker and publish skills already say how to open, mark and declare a
change, ask, wait, merge and record the result. Never repeat those rules in a
brief. Write, in this order:

1. The preamble, alone on the first line:
   - `Use the thurstack skill. Playbook: <name>. Stage: <id>.`, the playbook
     from the thurstack skill's table, the stage the first `id` under
     `stages:` in that playbook's file;
   - `Use the thurstack skill. Skill: <name>.` for one skill's job the router
     names, such as docs, publish or unslop;
   - `Use the thurstack skill.` alone when no playbook clearly fits: the
     router classifies, or falls back to figure-it-out.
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
7. Only what is task-specific: which repository each part belongs to, a check
   or result the user asked for beyond the repository's own gate.

Fleet follows a change only on a forge listed under `[forge.hosts]` in the
config; it refuses to declare any other. Report that to the user: thurstack's
setup adds github.com and gitlab.com, and other forges go there by hand. Never
edit the config yourself.

## Settings

thurstack reads settings from the repository, then the brief. VEGA writes the
brief's part:

- `merge.flow: ask`, unless the user or the repository's entry authorizes
  merging; `merge.flow: draft` when the user merges the change themselves.
  A Task grants no permission to merge, release or deploy.
- The repository's entry in `private/thurstack.yaml`, when it has one: a map
  from `owner/name` to the keys of thurstack's settings reference
  (`references/settings.md` in the thurstack skill). Write a nested key as a
  dotted line, such as `- merge.method: rebase`, and a list as JSON. The file
  is the user's and git ignores it; never quote it into public content.
- What the user says for this request, last, so it wins.

```yaml
acme/app:
  merge: {flow: direct, method: squash}
  review: {engine: thurview}
  facts: ["Merge only once the review scores 5/5 on the head."]
```

## Shared defaults

A TaskConfig holds defaults several Tasks share, and an EnvProvider supplies
environment values. Both are JSON resources applied like a Task: the provider,
then the config, then the Task.

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "EnvProvider",
  "metadata": {"name": "project-env"},
  "spec": {"data": {"PROJECT_MODE": "review"}}
}
```

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "TaskConfig",
  "metadata": {"name": "reviewer"},
  "spec": {
    "harness": "codex",
    "envFrom": [{"name": "project-env"}],
    "env": {"PROJECT_MODE": "careful"}
  }
}
```

A Task names it with `"configRef": {"name": "reviewer"}`; its own fields win.
Fleet freezes the resolved values before the first launch, so a later edit
affects only later Tasks. Literal values are readable by anyone who reads the
store: keep credentials in the user's own sources, and read Fleet's TaskConfig
and EnvProvider documentation before going beyond these examples.

## Apply and dispatch

1. Check `fleet get task NAME` first. If it exists, inspect it; never reuse a
   name for a different request. Only exit code 3 means not found.
2. Run `fleet apply -f dispatch/NAME.json --create-only` to create the
   suspended Task.
3. When its prerequisites are met, the work is authorized and it is not held,
   set only `spec.dispatch` to `true` in that file and run
   `fleet apply -f dispatch/NAME.json`.
4. Reply at once with the `Dispatched:` line. Never wait for the spawn, poll
   `fleet list` or read the result in the same turn: the running `fleet up`
   reconciles it and Fleet delivers the worker's messages into your session.

If the engine, authentication, resources or another prerequisite blocks dispatch,
report that exact blocker and create a bounded recovery Task when possible. If no
dispatch is possible, say so plainly. Never take over the requested assignment
inline or claim that it started.

## Follow-ups and overlapping work

The digest's `ws:` fields show which Tasks share a repository.

- More context, an added ask or constraint, or a correction for an existing
  Task's deliverable is an amendment, not a new Task:

  ```sh
  fleet amend NAME --text "Also cover the migration notes." --reason "the user asked"
  ```

  The worker keeps its session, worktree, branch and declared changes. A
  delivered amendment re-opens a Concluded Task, and the worker's next result
  names the new generation. Fleet refuses an amend for a Stalled or deleting
  Task or a full inbox. It accepts one while the worker is gone, but it waits
  for a session Fleet never respawns, so follow up on a Task with
  `attention:WorkerGone` with a new Task instead.
  A retry passes `--if-generation N`, where N is `metadata.generation` read
  before the first try; exit code 5 means the Task moved on, so re-read it
  rather than assume the amend landed. Update the Task's `limits` label when
  the user changes them.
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
