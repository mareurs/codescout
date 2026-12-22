---
kind: entry
status: inbox
title: edit_file in a linked worktree is refused for 22+ min while a stuck box command in the main checkout holds .codescout/write.lock
created: 2026-12-22
entry_kind: friction
friction_kind: other
log:
- '2026-12-22 inbox created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
session: 0ce94214-127a-4c6c-942a-cb8e0be46caf
severity: low
status_since: 2026-12-22
tool: edit_file
---

**What happened (2026-12-21, codescout, linked worktree .worktrees/memory-template-tests):** codescout `edit_file` on a Rust source in the worktree was refused with "write lock held by codescout-cli box quality/bugs edit" for 22+ min. The holder was a peer's `codescout box quality/bugs edit` in the main checkout (pid 2207156), stuck in the drift guard's `git log -p`. Native Edit was blocked by a hook, so the work stopped until the peer killed its process. My `codescout box frictions note` about it waited on the same lock, timed out and wrote nothing.

**Cause of the hang:** the bug [[2026-12-22-the-drift-guard-ran-git-log-p-over-every-code-commit-of-a]] (fixed in 69238d1c1, released at 92052cbe4).

**Left after that fix:** the lock is still one per repository. A slow box command in the main checkout blocks file edits in every linked worktree, and the refusal names the holder but no wait limit and no fix. A `frictions note` that needs the lock cannot record the lock friction itself.

**Worth checking:** whether an edit of a plain source file in a linked worktree needs the main checkout's write.lock at all, and whether the refusal could say how long the holder has run and how to reach its session.


## Evidence (auto)

- row 491407 · call:box quality/bugs/add · - · 2026-12-22 01:40:51.336 · exit code 2: the entry cannot be created: field "severity" is required by the collection readme and the entry has none (one of "high", "med", "low"); fix each problem named
