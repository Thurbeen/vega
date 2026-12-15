---
name: task-status
description: Inspect one Task's state and worker evidence, steer it through Fleet, and check a recorded result. Load for completion checks, steering, unknown state or recovery investigation; use status-digest for routine status.
license: MIT
---

# Report current Task state

Every `fleet` command reads `FLEET_CONFIG`. Routine status is the
status-digest board; open one Task only when a line needs a closer look:

```text
fleet status task NAME
fleet get task NAME
```

Summarize what you read in a line or two; never paste the resource.

Read phase, conditions, observedGeneration, brief receipt, session and result
together. A phase alone is not sufficient evidence. Compare observations with
the current spec generation, and the result's generation with the delivered
brief; stale observations stay stale.

Mission Control verifies the evidence relevant to the promised result. Do not redo
the worker's substantive assignment. Delegate an independent review or
diagnostic when verification itself requires substantive work.

| Observation | Report or action |
| --- | --- |
| Pending with dispatch false | Work has not been authorized to start. |
| `WorkspaceUnsupported` attention | The runtime cannot make one of the workspace URLs; nothing spawned. A corrected URL needs a new Task. |
| `TrustUnmapped` or `WorkspaceUntrusted` attention | The agent does not trust its workspace, or Fleet has no way to tell it to. Report the condition's message to the user; never answer a trust dialog yourself. |
| Spawned without a True `Briefed` condition | The brief is not confirmed delivered, so the work has not started. Never resend the brief or `fleet send` it. |
| Briefed | Brief delivery is recorded; completion is not yet recorded. |
| `BriefUndelivered` or `DeliveryQueued` attention | The text waits on a person, such as a dialog in the session. Report the condition's message to the user. |
| `Paused` condition True | The agent is stopped; Fleet resumes it for its next message or amendment. Not a failure. |
| Stalled or other NeedsAttention | Explain the recorded condition. Check the runtime before proposing recovery. |
| Unknown runtime answers | State is unknown. Do not create a replacement blindly. |
| Concluded with a result | A worker recorded a claim. Check the result and artifact evidence. |
| Releasing | Deletion is waiting for the session's release; do not bypass the finalizer. |

Inspect CLI errors and exit codes; never turn an unreadable store into an empty
queue. Never poll or wait in the foreground, and do not compete with the
engine's manager: changes reach you as Fleet messages in your inbox.

## Steering and the inbox

`fleet send NAME "MESSAGE"` queues a message in the Task's inbox; success means
queued, not delivered. Fleet delivers it, oldest first, when the session is
ready, even during a working turn, and records a receipt in
`status.deliveries`. A paused session is resumed to read it; a missing one
raises `WorkerGone` and is never respawned for a message. Send one prompt once:
a queued message is not lost, so never send it again as a fallback.

Steering is clarification, in-brief direction, a status request or a timely
update. It is not permission to perform the substantive assignment, edit the
worker's workspace or result, or impersonate the worker. Never type into a
worker's terminal, resend its brief or edit status.

`fleet send` to a Concluded session is conversation: it neither re-opens the
Task nor replaces its result. A follow-up on the same deliverable is a
`fleet amend` (see task-intake), which re-opens it until the worker records a
result for the new generation. A new substantive request requires a new Task.

## Declarations

thurstack workers declare as they go: a Draft (a plan or design to read), an
Artifact (one published for review, in revisions), a Decision or Ruling (a choice and its reason), a Finding (a problem to follow
up) and a Page (an incident that needs a person now). Read them in one line
each when the user asks what a worker planned, decided or found, or before
reporting a result:

```sh
fleet get task NAME | jq -r '.status.declared // [] | .[] | select(.kind | IN("Draft", "Artifact", "Decision", "Ruling", "Finding", "Page")) | "\(.kind) \(.id): \((.title // .text // "") | split("\n")[0])"'
```

Name a Finding or a Page in the report; quote no more than its first line.

## Artifacts and threads

Fleet relays a child's Artifact as `Child Task NAME (uid UID) declared an
Artifact (ID, revision N), awaiting review: TITLE`, then its summary and one
URL per view. Show the user the title, what changed and every URL. An Artifact
is not a request for approval: only a Question it names asks for one, and that
is answered with `fleet send NAME --answers ID TEXT`.

When the user comments on an Artifact, answers it or asks its worker about it,
send the message tied to the Artifact, never untied:

```text
fleet send NAME --about ID TEXT                    opens thread t-N on the current revision
fleet send NAME --about ID --anchor "QUOTE" TEXT   comments on the quoted passage
fleet send NAME --thread t-N TEXT                  continues a thread
```

`ID@REV` names an earlier revision. Fleet refuses an Artifact or a thread that
does not exist. The digest shows the new thread as `thread:t-N`. Read a Task's
threads in one line each:

```sh
fleet get task NAME | jq -r '.status.threads // {} | to_entries[] | "\(.key) \(.value.state) \(.value.artifact)@\(.value.revision): \(.value.messages[-1].text | split("\n")[0])"'
```

The worker's reply arrives as a Comment. Show it against its thread: name the
Artifact and the passage it answers. A thread is `open` until the worker
replies, `replied` when the user may answer, and `resolved` when a reply or a
new revision settles it; a new message re-opens it. Delivered is not answered:
report a thread the digest still shows as `thread:`, and never send it again.

## Declared changes

A worker's `cr:` line is a ChangeRequest Fleet mirrors from the forge. Read
`status.declared` and `status.forge` on the Task, and
`fleet get changerequest MIRROR` for its observations, gaps and conditions.
Forge feedback goes to the worker's inbox, not yours. Fleet never merges a
change, and missing observations or a stale head are not proof that checks or
review passed. Deleting a Task deletes neither its changes nor their mirrors.
Results and declarations are the
worker's to record: never record, declare or conclude for a worker.

## Verify a result

A result is the worker's claim; Fleet stores it without checking it. Whatever
the checks find, read the declarations above and name any Finding or Page in
the report. Before a `Done:` line, check in order and stop at the first that
fails:

1. The digest does not show `amended` for the Task, and the result's
   generation equals `status.brief.generation`. An amendment that is queued
   or not yet answered means the result no longer counts.
2. The outcome is `shipped`. `stuck`, `failed` or `not-applicable` goes to the
   user with the worker's summary.
3. The evidence the brief asked for is real. A change deliverable has a real
   declared URL on the requested base, and its ChangeRequest shows every
   check, CI run and review the user or the repository requires for this
   stage; a local commit, an undeclared change or a blocked required gate is
   not shipped. Any other deliverable, such as a deployment or a report, has
   the artifact or evidence its brief named, read from the Task rather than
   the summary.
4. A draft-only deliverable needs no ready or merge gate unless the user asked
   for one. Never infer authorization to publish that the request did not give.

Report it as `Done: NAME, outcome, URL`. When a check fails, say which one and
what the evidence shows.

A Concluded Task keeps its session and workspace until deletion. Delete only
when the user authorizes cleanup and the conversation no longer needs it:
`fleet delete task NAME`. The runtime then removes the worktree and keeps the
branch; uncommitted work goes to `refs/fleet/preserved/...` in the repository.
Confirm the work is pushed or no longer needed first. A `file://` directory
stays as it is.
