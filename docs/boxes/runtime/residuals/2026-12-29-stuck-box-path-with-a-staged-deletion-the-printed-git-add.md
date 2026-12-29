---
kind: entry
status: done
title: 'Stuck box path with a staged deletion: the printed git add fails with exit 128'
closed: 2026-12-29
created: 2026-12-29
direction: box
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-29 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: box-flush-open-cap
status_since: 2026-12-29
---

When a batched box entry is deleted on disk and its deletion is already staged, the hand-commit line printed by `src/cli/boxes/batch.rs::commit_by_hand` still runs `git add -- <path>`, which exits 128 so nothing is committed.

Older than `box-flush-open-cap` (`441118d82`), loud, found by reading only.

**Next step:** Omit `git add` in `src/cli/boxes/batch.rs::commit_by_hand` when the working blob is `Absent` (or use `git rm` / `git commit -- <path>` as appropriate), and add a row to the `src/cli/boxes/flush.rs` state table.

## Closed

Fixed in commit 4508026e9 (branch box-flush-open-cap, merged into experiments): for a missing working file the hand commit omits git add (`git commit -m ... -- <path>`), reproduced old exit 128 failure in test first and verified across 13 real repository states.
