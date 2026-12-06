# Shared defaults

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
