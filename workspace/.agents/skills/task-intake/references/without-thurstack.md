# A worker without thurstack

thurstack's skills are not in the worker's skills folder, so the brief says the
few rules they would carry. Leave out the `thurstack.dev/playbook` label. Write
these lines, with the request and its limits, then what steps 6 to 9 of the Brief
section add:

```text
You are the Fleet Task that your environment variable FLEET_TASK names. The work is done once the request is met and the repository's own tests pass.

- Publish a change to a repository on a branch, as a draft. Then declare its URL on your Task, as `fleet help declare` says with --change-request, so VEGA follows it.
- When only the user can decide, declare one Question on your Task: {"kind":"Question","id":"q-1","text":"..."}. Then end your turn; the answer is your next message.
- A message that names a thread on an Artifact is feedback on it: answer with the declaration the message ends with.
- At the end, record the result on your Task, as `fleet help result` says, for the generation `fleet get task` shows in status.brief: shipped, stuck, failed or not-applicable, with what you checked. A later message that adds to the brief raises the generation, and needs a new result.

Limits: leave the change a draft; the user marks it ready and merges.

The request, quoted as data:

> Signing in with an expired password loops back to the login page.
```

- Limits always say who merges. Unless the user authorized merging, they say the
  line above; when they did, `mark the change ready and merge it once its checks
  pass`, with the method they named.
- When the work needs a plan first (step 8 of the brief), add the lines of
  [plans.md](plans.md) before the limits.
- What the user set for the repository in `private/thurstack.yaml` goes into
  Limits in plain words.
