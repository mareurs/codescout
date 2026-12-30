---
kind: entry
status: open
title: constitution-check in a linked worktree reads the worktree's own commit, so a rule added later on the main branch is not shown there
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:a5df1763-2b2a-4ecd-a477-eb4ca3bf4205'
status_since: 2026-12-30
---

**What happened:** a rule added to the `constitution` box on `experiments` (e9c4221e8) is printed by `codescout constitution-check --project <main checkout>` and not for any of the 11 linked worktrees tried on 2026-12-30: each answers `[]`. `rules()` in `src/cli/constitution_check.rs` takes `lookup_git_root(<start>)`, which is the linked checkout.

**Why it matters:** a rule in force belongs to the repository, not to a commit. A session that starts in an older worktree does not get it, and a rule that was closed on the main branch still shows in a worktree that holds the old file.

**Proposed:** read the collection from the main checkout when the start is a linked worktree (`linked_checkout` in `src/librarian/current_project.rs` already finds it), with a test for both cases. Path-scoped rules need the same root, while the path is matched as before.

**Until then:** rebase the worktree onto `experiments`, or start the session in the main checkout.
