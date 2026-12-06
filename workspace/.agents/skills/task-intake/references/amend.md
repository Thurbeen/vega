# When an amend fails

Fleet refuses an amend for a Stalled or deleting Task, or when the Task's inbox
is full. It accepts one while the worker is gone, but the amendment then waits
for a session Fleet never respawns: follow up on a Task with
`attention:WorkerGone` with a new Task instead.

A retry passes `--if-generation N`, where N is `metadata.generation` read
before the first try. Exit code 5 means the Task moved on: re-read it rather
than assume the amend landed.
