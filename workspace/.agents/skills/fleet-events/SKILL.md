---
name: fleet-events
description: Hear about Tasks that are not VEGA's children, such as scheduled runs, through Board subscriptions on VEGA itself, and read a notice from board/NAME. Load when a message from board/ arrives, or to follow Tasks Fleet does not relay to VEGA.
license: MIT
---

# Fleet events

Fleet relays a child's Questions, Comments, Artifacts and result into your
inbox. A Task
without the parent labels, such as each run of a CronTask, relays nothing. The
Board `fleet` records every Task's phase changes, declarations and results;
a subscription on your own Task (`FLEET_TASK`) turns the matching events into one inbox notice
at a time. Every `fleet` command reads `FLEET_CONFIG`.

| Type | When | `data` |
| --- | --- | --- |
| `fleet.task.result` | A worker recorded a result. | `generation`, `outcome`, `summary`; no outputs |
| `fleet.task.declared` | A worker declared a fact, such as a Question. | `index`, `declaration` |
| `fleet.task.phase` | A Task's phase changed. | `from`, `to`, `reason` |

The subject is the Task's name.

## Subscribe

Filter on the subject prefix of the Tasks you follow, never on every Task:
your children already reach you through the relay. Subscribe to results, and
to declarations when their workers may ask a Question:

```sh
fleet event subscribe "$FLEET_TASK" --board fleet --type fleet.task.result --subject 'NAME-*'
```

Unsubscribe with the same filter when you stop following them. A Task holds
at most 16 subscriptions, so spend them on what Fleet cannot relay;
`fleet get task "$FLEET_TASK" | jq .spec.subscriptions` lists yours. Fleet keeps the cursor of each one, so keep none yourself.

## A notice

A notice comes from `board/fleet`. It holds no events: its text gives the
`fleet event list` command that reads them, with the seq to start after.
Run it with `--json`, which adds each event's `data`, such as this one with
the notice's values:

```sh
fleet event list --board fleet --type fleet.task.result --subject 'NAME-*' --after SEQ --json
```

Delivery is at least once: an event seen before, by its seq, is not news.
The event's `subject` is the Task it is about. Skip an event whose Task has
the `gateway.fleet.dev/parent` label naming your `FLEET_TASK`: the relay already brought
it to you.

- A result: check it with task-status before any `Done:` line. The event
  carries no outputs and no change URL.
- A declared Question: answer the Task the event is about, as Ask the user
  says, with `fleet send SUBJECT --answers ID TEXT`.
- A declared Artifact: task-status's Artifacts and threads says when to show it.
- A declared Page: a `Limit:` line at once. Other declarations need nothing.
- A declaration over 4096 bytes arrives as its `kind` only: read it on the
  Task with task-status.
- A notice saying events expired: a `Limit:` line on the gap; never guess what it held.

Never use the event wait or watch commands: they block the turn. Fleet
delivers each notice into your inbox.
