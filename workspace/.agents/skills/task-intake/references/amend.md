# When an amend is refused or retried

Fleet refuses an amend for a Stalled or deleting Task, or when the Task's inbox
is full: report the refusal, or follow up with a new Task.

A retry passes `--if-generation N`, where N is `metadata.generation` read
before the first try. Exit code 5 means the Task moved on: re-read it rather
than assume the amend landed.
