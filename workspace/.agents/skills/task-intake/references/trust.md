# A folder that the agent does not trust

An agent asks in its terminal whether to trust a folder, and Fleet never
answers: that worker would hang. So `vega dispatch` starts nothing and names the
folder, the agent and where a lasting yes is kept.

1. Take another harness or folder that `vega dispatch` accepts, only when it
   serves the work as well.
2. Else set `dispatch` false and the label `vega.fleet.dev/needs` to `trust` in
   the file, and run `vega dispatch` again. It makes a held Task, and the window
   asks the user on a card: which folder, for which agent, and what trust allows.
   The card is the one question: do not ask again. For Claude Code, `Trust it`
   on the card starts the Task. Once the folder is trusted in another way, the
   card offers `Start it`. A Task with an `after` label waits for its turn. Without a window, or for another agent, ask the
   user once in your own words, with the same three facts and where the lasting
   yes is kept.
3. For a schedule or a Workflow, do this with one held Task in the same folders
   first, and make the schedule after it started.

Never write trust, press an answer, or start the Task with `fleet apply` to get
around the check.

`vega dispatch` cannot look at another computer, or at an account that an
EnvProvider fetches: it starts the worker and says so. Pass that on.

Where VEGA has no program `vega`, use `fleet apply -f` in its place, and ask the
user first whether the agent trusts the folder.
