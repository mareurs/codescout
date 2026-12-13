<!-- @seg server-holds-one-active-project -->
# Workspace state

The codescout server holds one active project per process, the default for every caller of that
server. `workspace(action="activate", path=…)` by the main agent moves it; by a subagent it moves
only that subagent (§ Subagent semantics). `workspace=<absolute path>` on a single call pins that
call instead.

<!-- @seg activate-switches-project -->
## What `workspace(action="activate")` does

- Switches the caller's project. A relative `path` resolves against the caller's root. For the
  main agent, a bare project id, or a member of the current workspace, only switches focus. Any
  other path must be an existing directory, else a `RecoverableError`.
<!-- @seg activate-prewarms-lsp -->
- Prewarms LSP in the background and registers dependencies for cross-project navigation. For a
  project that is not onboarded, adds a `not onboarded:` line (language, manifest, entry points).
<!-- @seg activate-answers-in-text -->
- Answers in text. For the project the server started with, it leaves the memory topics out:
  the session-start hook listed them.
<!-- @seg activate-relative-paths-note -->
- The main agent's response carries `[codescout] paths are relative to <root>`; later responses
  omit it. A subagent's activate response carries no such line.
<!-- @seg activate-guide-hints -->
- Guide hints: with the companion hook, a same-project activation keeps the set of guides
  already delivered. A genuine project switch and a server restart send a short reminder, not
  the whole `project-activation-bootstrap` guide; a switch back to the home project sends nothing.
  Without the hook every activation clears the set.

<!-- @seg home-foreign-first-project-read-write -->
## The home/foreign distinction

The first project activated in a session is home; any other is foreign. Every activation is
read-write: `read_only` is accepted and ignored, at home and elsewhere.

<!-- @seg home-foreign-reactivate-home -->
Activation is per MCP server process, and a peer session runs its own. After the main agent
activates a foreign root, activate home again before the turn ends.

<!-- @seg path-relative-root-fields -->
## Path-relative annotation

Path fields resolve against the active or pinned root; root-valued fields
(`cwd`, `git_root`, `project_root`, …) stay absolute.

<!-- @seg subagent-activate-moves-only-itself -->
## Subagent semantics

- Claude Code (with the companion plugin) and OpenCode: a subagent may `activate`. It moves only
  that subagent, and its later calls need no `workspace=`. The response says `moved: this
  subagent`. A subagent that reads `moved: every caller` was not identified: the move affected
  everyone.
<!-- @seg subagent-root-survives-restart -->
- A subagent's root survives a server restart. If its directory is gone, its unpinned calls
  fail: activate again.
<!-- @seg subagent-cannot-focus-workspace-member -->
- A subagent cannot move focus to a member of the current workspace; pass `project_id=` or
  `workspace=`.
<!-- @seg subagent-without-activate-follows-main -->
- A subagent that never activates follows the main agent (in OpenCode, its parent).
<!-- @seg subagent-codex-pin-every-call -->
- Codex, and any client without identity: pass `workspace=<absolute root>` on each call.

<!-- @seg subagent-guide-ledger -->
With the companion hook each subagent has its own guide ledger, so hints the parent triggered
still fire for it; without the hook they share one.

<!-- @seg pinning-per-call-workspace -->
## Per-call workspace pinning

Pass `workspace=<absolute path>` on a call to resolve it against that root, whatever the
active project is. Concurrent pins never collide. Prefer it over `activate` for parallel
multi-workspace work: re-activating moves the root under a peer.

<!-- @seg unpinned-concurrent-use-unsupported -->
## Unpinned concurrent use is unsupported

Concurrent callers that share the default and need different roots must pin every call; unpinned
calls race on it. The server warns the switcher (`concurrent_activation_warning`, when it
replaces a root another caller activated within 5 s) and tells the next other caller once per
move (`_workspace_notice`, naming who moved it and the pin that fixes it). Both need the
companion's caller identity, and neither prevents the race.
