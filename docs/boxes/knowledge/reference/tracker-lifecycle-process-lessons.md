---
kind: entry
status: dropped
title: 'Tracker lifecycle: Process lessons'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- On this shared checkout, merge into `experiments` by merging it INTO the feature branch inside the worktree, then `git merge --ff-only` in the main checkout (a real merge there would commit a peer's staged paths). `experiments` moves every few minutes: merge and fast-forward back to back. If it moves during the gate and the new commits are docs only, merge them and fast-forward without a second gate run. For the integration branch, the same route applies with `integration/identity-lifecycle-20261114` in its own worktree.
- `./bundled/fmt-mine.sh` refuses lifecycle files with a shared-workspace attribution message; `rustfmt --edition 2021 <file>` works and the commit hook checks `rustfmt --check`.
- The gate's lean lane can fail `migrate::sqlite_memory_vectors::hardening_tests::empty_rebuild_still_rechecks_every_backup_byte_before_commit` when Python runs beside it (known load-sensitive: docs/boxes/quality/bugs/2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores.md). It passed 5/5 alone and on a re-run; re-run once before investigating.
- Removing a finished worktree is blocked by untracked codescout files: see docs/issues/2026-11-12-git-worktree-remove-refuses-after-codescout-and-agent-briefs-leave-untracked-files-in-a-worktree.md. Never name a subagent scratch file outside `.superpowers/` (git-ignored).
- Ask the owner of a branch by its commits: every commit made by a Claude session carries a `Session-Id:` trailer (`git log --format='%(trailers:key=Session-Id,valueonly)'`). A guessed owner was wrong once; the trailer was right.
- A peer-session name changes after compaction (this session was `codescout-7e`, `-4a`, `-51`; the identity session `codescout-2a`, `-5f`); the session id does not. Take the SID from an Enumerate row.

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
