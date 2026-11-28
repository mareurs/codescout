---
kind: entry
status: open
title: The worktree read notice was removed outright; check from transcripts whether reads in a worktree now answer about the wrong tree
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:37425ac2-c47a-4199-a114-863e8307384b'
severity: low
status_since: 2026-11-23
unverified: Whether any session still works in a linked worktree without activate, now that the notice is gone.
---

**Summary:** `worktree_read_notice` (src/tools/core/types.rs) attached a `_workspace_notice` to every unpinned tool response in a repo with linked git worktrees. It was removed on 2026-11-23 because it was noise on every call (this checkout has 32 Codex worktrees under ~/.codex/worktrees) and because EnterWorktree will be ignored. Open to decide in a few days whether the removal needs a fix.

**Symptom:** Before removal, every response carried: "Reads are resolving against ... This repo also has linked git worktrees [...] and no project has been explicitly activated ...". After removal, a session that works in a worktree without `workspace(action=activate)` gets no signal that reads resolve against the main checkout.

**Reproduction:** Linked worktrees exist; do not activate a project; run `run_command("git log -1")` from a worktree cwd. The answer describes the main checkout.

**Root cause:** The notice answered bug [[2026-08-17-worktree-reads-resolve-against-the-old-project]] (2026-08-17: after EnterWorktree, git reconnaissance silently described the main checkout, 1091 commits off). The notice fired on the presence of worktrees, not on a real mismatch, so its noise grew with the worktree count.

**To verify (about 2026-11-27):** search session transcripts for reads or run_command git calls made from a linked-worktree cwd with no activate call, and check whether any answered about the wrong tree. If none, close as wontfix. If some, restore the notice conditioned on cwd inside a listed worktree that differs from the resolved root.
