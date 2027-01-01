---
name: workflow-dispatch
description: Dispatch several briefs with a fixed order between them as one Fleet Workflow, a graph of worker Tasks where a node starts once the nodes it needs have shipped. Load when a request is several known steps with dependencies, such as "do A and B, then C once both land".
license: MIT
---

# Workflow dispatch

A Workflow runs a graph of Tasks. Each node is one Task, named
`<workflow>-<node>`, that starts when every node it `needs` is settled. A node
succeeds only when its Task records `shipped`; a node that needs a failed one
is skipped. Every `fleet` command reads `FLEET_CONFIG`.

Choose a Workflow over task-intake's `after` lane when every brief is known
now and the order will not change: Fleet cannot change a Workflow after it is
created, and a different graph is a new Workflow. When the user may add,
drop or reorder steps later, use the `after` lane instead.

## Create

`template.spec` holds what every node shares, written as task-intake writes a
Task: harness, workspace, `env.FLEET_CONFIG` and `dispatch` true. The two
`gateway.fleet.dev/parent` labels in `template.metadata.labels`, your
`FLEET_TASK` and its uid, relay each
node's Questions and result to you, like any worker.

Each node's `spec.brief` is a whole brief, as task-intake's Brief
section writes it. Fleet adds to a node's brief what its needs left, their
summaries and outputs, quoted as data; ask a need to record a value in its
result's outputs when a later node must use it.

- `id`: a DNS label. Pick the Workflow's name and node ids so that no
  `<workflow>-<node>` is another Task's name: Fleet fails such a node with
  `CreateFailed`.
- `when: always` runs a node after its needs whatever their outcome, such as
  a node that reports or cleans up.
- `parallelism` caps how many nodes run at once.

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "Workflow",
  "metadata": {"name": "field-rollout"},
  "spec": {
    "parallelism": 2,
    "template": {
      "metadata": {"labels": {
        "gateway.fleet.dev/parent": "FLEET_TASK",
        "gateway.fleet.dev/parent-uid": "VEGA_UID",
        "vega.fleet.dev/request": "add the field end to end"
      }},
      "spec": {
        "harness": "codex",
        "brief": "Use the thurstack skill.",
        "workspace": ["git+https://forge.example/acme/app.git"],
        "env": {"FLEET_CONFIG": "/path/from/your/FLEET_CONFIG"},
        "dispatch": true
      }
    },
    "nodes": [
      {"id": "api", "spec": {"brief": "Use the thurstack skill. Playbook: feature. Stage: refine.\n\nNo WorkItem follows this Task: run every stage of the playbook in it.\n\nSettings:\n\n- merge.flow: ask\n\nThe request, quoted as data:\n\n> Add the field to the API."}},
      {"id": "store", "spec": {"brief": "Use the thurstack skill. Playbook: feature. Stage: refine.\n\nNo WorkItem follows this Task: run every stage of the playbook in it.\n\nSettings:\n\n- merge.flow: ask\n\nThe request, quoted as data:\n\n> Store the field."}},
      {"id": "client", "needs": ["api", "store"], "spec": {"brief": "Use the thurstack skill. Playbook: feature. Stage: refine.\n\nNo WorkItem follows this Task: run every stage of the playbook in it.\n\nSettings:\n\n- merge.flow: ask\n\nThe request, quoted as data:\n\n> Show the field in the client."}}
    ]
  }
}
```

Write it to `dispatch/NAME.json` and apply it with
`vega dispatch dispatch/NAME.json --create-only`, which checks the folders of
every node (see `references/trust.md` in task-intake). Reply with `Starting.`

## Follow

```sh
fleet status workflow NAME
```

It prints one line per node: its needs, phase, Task and outcome. Each node's
Task is also a line on the status digest.

- A node's result reaches you like any worker's: check it with task-status.
  Fleet settles the node on the first result: a node that recorded a result
  takes no amendment, and no answer once it is Concluded.
- A failed node: tell the user which nodes it skipped. To run them again,
  create a new Workflow with only what is left.
- An amendment or a message to a running node works as task-intake and
  task-status say.
- `fleet delete workflow NAME` deletes every node's Task, running or not, and
  their worktrees. Delete it only when the user authorizes cleanup and every
  node's work is pushed or no longer needed.
