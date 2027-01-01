---
name: recurring-dispatch
description: Run the same brief on a schedule as a Fleet CronTask, hear each run's result, and pause, change or stop the schedule. Load when the user asks for work every night, hour or week, or to change or stop scheduled work.
license: MIT
---

# Recurring dispatch

A CronTask creates a new Task from its template at each time of a cron
schedule. Each run is named `NAME-<minutes since 1970>` and labelled
`crontask.fleet.dev/name`. Every `fleet` command reads `FLEET_CONFIG`.

Fleet refuses the `gateway.fleet.dev/` labels on a template, so a run is not
your child and relays nothing. You hear of it through a subscription on
yourself (see fleet-events). Label the template `vega.fleet.dev/by` with your
`FLEET_TASK`, so its runs reach your status digest and no other VEGA's.

## Create

Write the template's `spec` as the task-intake skill writes a Task's: the
brief, harness, workspace and `env.FLEET_CONFIG`, with
`dispatch` true. Each run works in a fresh worktree, so its brief must stand
alone; the brief's Settings and Limits apply to every run.

- `schedule`: five cron fields, or `@hourly`, `@daily`, `@weekly`. Fleet reads
  it in UTC: convert the user's time with the offset `date +%z` prints, and
  say the UTC time back. It stays in UTC, so a local time moves by an hour
  when daylight saving changes; tell the user.
- `concurrencyPolicy`: `Forbid`, the default, skips a time while the last run
  works. `Replace` deletes that run and its worktree; use it only when the
  user accepts losing an unfinished run.
- `startingDeadlineSeconds` skips a time seen late, after downtime.
- `historyLimit` keeps that many finished runs; Fleet deletes the older ones.

```json
{
  "apiVersion": "fleet/v1alpha1",
  "kind": "CronTask",
  "metadata": {"name": "nightly-health"},
  "spec": {
    "schedule": "0 3 * * 1-5",
    "concurrencyPolicy": "Forbid",
    "startingDeadlineSeconds": 3600,
    "historyLimit": 3,
    "template": {
      "metadata": {"labels": {"vega.fleet.dev/request": "nightly health sweep", "vega.fleet.dev/by": "FLEET_TASK"}},
      "spec": {
        "harness": "codex",
        "brief": "Use the thurstack skill. Playbook: health-sweep. Stage: monitor.\n\nNo WorkItem follows this Task: run every stage of the playbook in it.\n\nSettings:\n\n- merge.flow: draft\n\nThe request, quoted as data:\n\n> Check the app every weekday night and report what needs attention.",
        "workspace": ["git+https://forge.example/acme/app.git"],
        "env": {"FLEET_CONFIG": "/path/from/your/FLEET_CONFIG"},
        "dispatch": true
      }
    }
  }
}
```

Write it to `dispatch/NAME.json`, apply it with
`vega dispatch dispatch/NAME.json --create-only`, which makes no schedule whose
agent does not trust a folder (see `references/trust.md` in task-intake), then subscribe to its runs'
results and Questions:

```sh
fleet event subscribe "$FLEET_TASK" --board fleet --type fleet.task.result --subject 'NAME-*'
```

```sh
fleet event subscribe "$FLEET_TASK" --board fleet --type fleet.task.declared --subject 'NAME-*'
```

Choose a name no other Task starts with, and never give a later Task a name
that starts with it, so the subject prefix matches only these runs. Each
schedule spends two of the 16 subscriptions a Task may hold. Reply with one line: the
request and its schedule in UTC.

## Follow and change

- `fleet status crontask NAME` shows the phase, the last and next time, and
  the runs still working. Each run is also a line on the status digest.
- A run's result reaches you as a fleet-events notice: check it with
  task-status, and report a failed run at once: `historyLimit` deletes older
  finished runs, failed or not.
- Nobody watches a run start, and trust can go away. Whenever you look at the
  schedules, run `vega trust`: it names each schedule with a folder that its
  agent does not trust. Tell the user.
- Change the schedule or brief: edit the file and `vega dispatch` it. It
  applies from the next run; runs already made keep their brief.
- Pause: set `spec.suspend` to `true` and apply; `false` resumes. Running
  runs go on.
- Stop: `fleet delete crontask NAME`. Runs already working go on, so keep the
  subscriptions until every run left has a result on the digest, then
  unsubscribe with the same filters. The runs stay: delete them only when the
  user authorizes cleanup, as task-status explains.
