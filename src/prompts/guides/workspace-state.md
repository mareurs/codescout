# Workspace state

The codescout server holds one active project per process, shared by every caller in the
session: the parent and its subagents. `workspace(action="activate", path=…)` moves it;
`workspace=<absolute path>` on a single call pins that call instead.

## What `workspace(action="activate")` does

- Switches the active project. A bare project id, or a member of the current workspace, only
  switches focus. Any other path must be an existing directory, else a `RecoverableError`.
- Prewarms LSP in the background, registers dependencies for cross-project navigation, and
  returns `project_hints` (language, manifest, entry points, build commands).
- Its response carries `[codescout] paths are relative to <root>`; later responses omit it.
- Guide hints: with the companion hook, a same-project activation keeps the set of guides
  already delivered. A genuine project switch and a server restart send a short reminder, not
  the whole `project-activation-bootstrap` guide; a switch back to the home project sends nothing.
  Without the hook every activation clears the set. Call `get_guide(topic)` whenever you need
  a body again.

## The home/foreign distinction

The first project activated in a session is home; any other is foreign. `read_only` defaults
to false at home and true elsewhere, and an explicit value wins at either. A read-only
refusal names `ack="@ack_…"`: replay the refused call with it to make that one write.

Activation is per MCP server process: one process serves one client session and its subagents,
and a peer session runs its own. After activating a foreign root, activate home again before
the turn ends.

## Path-relative annotation

Path fields resolve against the active root; root-valued fields (`cwd`, `git_root`,
`project_root`, …) stay absolute. The allowlists and what is never rewritten:
`get_guide("progressive-disclosure")` § Path-relative annotation.

## Subagent semantics

A subagent that shares the parent's server shares its active project and path banner. With
the companion hook each subagent has its own guide ledger, so hints the parent triggered
still fire for it; without the hook they share one. A subagent that activates another root
moves the parent's default too, so brief subagents to pin, not to activate.

## Per-call workspace pinning

Pass `workspace=<absolute path>` on a call to resolve it against that root, whatever the
active project is. Concurrent pins never collide. Prefer it over `activate` for parallel
multi-workspace work, and when a peer activated read-only: re-activating with
`read_only=false` would flip the root under them.

## Unpinned concurrent use is unsupported

Concurrent callers on different roots must pin every call; unpinned calls race on the one
default. The server warns the switcher (`concurrent_activation_warning`, when it replaces a
root another caller activated within 5 s) and tells the next other caller once per move
(`_workspace_notice`, naming who moved it and the pin that fixes it). Both need the
companion's caller identity, and neither prevents the race.
