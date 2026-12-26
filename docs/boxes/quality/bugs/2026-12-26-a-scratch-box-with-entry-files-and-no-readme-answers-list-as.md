---
kind: entry
status: open
title: A scratch box with entry files and no readme answers list as 'has no scratch box'
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:7c91c80f-2c6d-4ad2-9539-6483942a3c02'
severity: med
status_since: 2026-12-26
anchors:
- src/cli/boxes/scratch.rs sha256:2535074939ce4a1e750d297e52e4a0fc7c579be742e5ad359c405ad960112f74
---

**Summary:** `Scratch::exists()` in `src/cli/boxes/scratch.rs` tests only for `readme.md`. A scratch box that lost its readme but still holds entry files answers as if the session never had a box.

**Reproduction** (0.15.0, 2026-12-26, throwaway repository and HOME): `codescout box scratch add --kind plan --title P`, then remove `docs/boxes/scratch/scratch/readme.md` of that box.
- before: `codescout box scratch --session <id> list --json` gives 1 entry;
- after: exit 0, `entries: []` and the note "has no scratch box". The entry file is still in the folder.

**Impact:** a consumer that asks whether a session left open work reads the session as clean while an open plan or question is on disk. An owner that asks for its own list gets `entries: []` with no note at all (read in the source, `missing()`).

**Fix (proposal):** `exists()` is also true when the collection folder holds an entry file, so that the load refuses and names the missing readme. `add` and `handoff` use the same test: check what each does with such a box. A box that is really absent must keep today's answer (exit 0, empty list, the note).

**Before you edit:** the worktree `promote-ruling` had uncommitted changes in `scratch.rs` on 2026-12-26.

**Related:** [[2026-12-26-box-json-answers-leave-out-unparsed-or-unreadable-entries]], the same silence in `box`, `decisions` and `timeline`.
