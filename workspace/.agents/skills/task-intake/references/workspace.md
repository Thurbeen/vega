# Workspace details

The task-intake skill covers one repository on this machine. These cases come
up less often.

Several URLs give one directory each under the same Task. Say in the brief
which repository each part of the work belongs to.

A mapped checkout has a working tree and its `origin` is the repository on
the forge; a bare or missing one falls back to `git+https`. Its path stays in
the manifest: never put it in public content.

Deleting the Task removes its worktree. The branch stays, and uncommitted
work goes to `refs/fleet/preserved/<key>/<name>` in the repository.

A Task waiting with `WorkspaceUnsupported` named a URL its runtime cannot make:
fix the URL in a new Task.

A Task runs on this machine unless its manifest sets `host`. Another place is
`<runtime>/<place>`, from `fleet runtime places`, only when the user asks for
it.

## Files the user attached

A message can end with an `<attached-files>` block: one path per line. Each file has a folder
of its own. Hand one on only when the user means it for the worker.

- A new Task on this machine: add `file://` and the folder of the file, not the file, to
  `spec.workspace`, after the repository. Name the file in the brief by its name alone.
- A running worker on this machine: `fleet send NAME "The user's file is at PATH"`.
- Another machine: Fleet copies no file there. Say so, and ask the user for a link.

The worker reads the original: tell it to copy the file before it changes it.
