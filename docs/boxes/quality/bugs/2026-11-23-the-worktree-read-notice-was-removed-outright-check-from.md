---
kind: entry
status: wontfix
title: The worktree read notice was removed outright; check from transcripts whether reads in a worktree now answer about the wrong tree
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:37425ac2-c47a-4199-a114-863e8307384b'
- '2026-11-28 open -> wontfix codescout:anonymous'
- '2026-11-28 edited:unverified codescout:anonymous'
severity: low
status_since: 2026-11-28
unverified: Whether a Codex client reuses an MCP server rooted at main after switching to a linked worktree without a workspace pin.
---

**Summary:** `worktree_read_notice` (src/tools/core/types.rs) attached a `_workspace_notice` to every unpinned tool response in a repo with linked git worktrees. It was removed on 2026-11-23 because it was noise on every call (this checkout has 32 Codex worktrees under ~/.codex/worktrees) and because EnterWorktree will be ignored. Open to decide in a few days whether the removal needs a fix.

**Symptom:** Before removal, every response carried: "Reads are resolving against ... This repo also has linked git worktrees [...] and no project has been explicitly activated ...". After removal, a session that works in a worktree without `workspace(action=activate)` gets no signal that reads resolve against the main checkout.

**Reproduction:** Linked worktrees exist; do not activate a project; run `run_command("git log -1")` from a worktree cwd. The answer describes the main checkout.

**Root cause:** The notice answered bug [[2026-08-17-worktree-reads-resolve-against-the-old-project]] (2026-08-17: after EnterWorktree, git reconnaissance silently described the main checkout, 1091 commits off). The notice fired on the presence of worktrees, not on a real mismatch, so its noise grew with the worktree count.

**To verify (about 2026-11-27):** search session transcripts for reads or run_command git calls made from a linked-worktree cwd with no activate call, and check whether any answered about the wrong tree. If none, close as wontfix. If some, restore the notice conditioned on cwd inside a listed worktree that differs from the resolved root.

## Closed

The Codex launch path tested on 2026-11-28 does not require the repository-wide notice. Stock Codex CLI 0.172.0 ran its app server from a disposable repository's main checkout. Two ephemeral threads selected the main checkout and a linked worktree respectively. A wrapper recorded the MCP child's launch directory before execing the installed CodeScout binary. In both cases the launch directory matched the thread's cwd, and the MCP status request returned a result. An end-to-end control then started both threads in a single Codex app-server process and called CodeScout through mcpServer/tool/call. Alternating main, linked, and main again returned their respective commits. A linked workspace pin on the main thread returned the linked commit. Each call returned without the removed notice.

In a separate direct stdio control using that CodeScout binary (0.15.0, build reports d73d26d1d with a dirty build), the two checkouts had different commits. An unpinned run_command returned the linked commit when the server started from the linked cwd. It returned the main commit when started from the main cwd. An explicit workspace pin on the latter server returned the linked commit. None of those replies had the removed notice. The main-root case is still reproducible if the caller uses a server already rooted at main and supplies neither the linked startup cwd nor a workspace pin.

The local active and archived Codex rollouts dated 2026-11-23 through 2026-11-28 contained 135 distinct files, 62 with the main checkout as a recorded cwd. None recorded a matching CodeScout linked-worktree cwd in session or turn context, or a function call with an explicit matching workdir. This is the scope of the transcript check, not evidence about an already-running server reused from a different checkout or a switched worktree that is absent from the recorded context. Reopen if a transcript shows such a mismatch and the resulting wrong checkout read.
