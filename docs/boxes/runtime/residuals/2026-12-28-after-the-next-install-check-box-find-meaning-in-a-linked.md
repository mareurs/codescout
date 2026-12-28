---
kind: entry
status: done
title: 'After the next install: check box find --meaning in a linked worktree, and time it with no index'
closed: 2026-12-28
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 blocked created codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
- '2026-12-28 blocked -> done codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
status_since: 2026-12-28
---

**What:** `dc279b303` is on `experiments` and in no installed binary (installed at filing: `3a53331e3`). The operator stopped the release build on 2026-12-28. The merged tree was never compiled whole: the tests ran on the branch before the merge.

**Why it matters:** the session-start text of codescout-companion already sends every session to `codescout box find --meaning "<words>"`. With the old binary a linked worktree answers with a text search of one word, 4 to 43 KB.

**Do after the install:**
- In a linked worktree run `codescout box find --meaning "<words>"`: about 1.5 KB, with the note that the hits come from the main checkout. Then close [[2026-12-28-box-find-meaning-in-a-linked-worktree-answers-with-4-to-43]].
- Time the same call in a project with no semantic index. The debug build took 14 to 27 s over 50 boxes. If the release build takes more than a few seconds, make it faster: every project with no index uses it at the start of a task.

**Not run:** clippy, the gate and the full suites on this change.

## Closed

Checked with the installed 68421008c: linked worktree 1.3 KB in 0.9 to 2.5 s; a copy of the 50 boxes with no index 1541 bytes in 1.6 to 2.0 s (release build).
