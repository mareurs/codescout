## What `workspace(action="activate")` does

- Switches the caller's project. A relative `path` resolves against the caller's root. For the
  main agent, a bare project id, or a member of the current workspace, only switches focus. Any
  other path must be an existing directory, else a `RecoverableError`.
