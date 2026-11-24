# Project Activation Bootstrap

You just activated a project. Load what it already knows before you explore or edit.

## Phase 0 — load what the project already knows (do FIRST)

- `memory(action="list")`, then read the topics matching your task.
  `architecture`, `gotchas`, and `conventions` usually pay off.
- Bug or regression work:
  `doc(action="find", kind="bug", filter={"status": {"in": ["open", "taken", "investigating", "zombie"]}})` —
  the known-bug ledger. `open` alone hides `taken` (a live session holds it),
  `investigating` (no live owner) and `zombie` (a recurrence check, not a task).
  Don't re-file a filed bug as new; mark a rediscovery KNOWN and cite the ledger path.
- If a `get_guide` topic matches your area (`error-handling`,
  `progressive-disclosure`, `workspace-state`, `librarian`,
  `tracker-conventions`, `untrusted-content`), read it — it states the contract whose violations you
  hunt.
- Long task: use `run_in_background=true`, end your turn, and the companion hook wakes you.
  Do not poll. Subagents get no wake.

## Verify at the bytes — ALWAYS VERIFY

A finding cites lines you read (`symbols include_body` / `read_file`) or output you saw, not a
grep hit, a doc or a memory. A claim about how a tool behaves needs the call run once. A doc
the code contradicts is itself a finding.

## Before you plan or touch a contract — run reconnaissance

If you will write a plan or change a struct / function signature / API contract,
read the real symbols and tool output first, and record any gap you find.

- Claude Code: `/codescout-companion:reconnaissance` does this.

## When you dispatch subagents — brief them

Pass what you loaded: memories read, open bugs, prior results. For a guide, name the topic so
the subagent calls `get_guide` itself; never say it is loaded, because your context is not
theirs (Iron Law 6).
