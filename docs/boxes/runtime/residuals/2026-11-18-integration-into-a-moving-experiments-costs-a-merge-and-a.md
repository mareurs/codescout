---
kind: entry
status: done
title: Integration into a moving experiments costs a merge and a gate round each time the delta touches code
closed: 2026-11-21
created: 2026-11-18
direction: box
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: session 2026-11-18
status_since: 2026-11-21
---

**Observed 2026-11-18:** `experiments` moved between my gate and my fast-forward in three of the four integrations of this stretch (the residuals wave, the inode sweep, the Windows fix); the residuals box found it unmoved. Each of the three needed two merges of `experiments` into the branch, and a decision about the gate each time.

**Rule we used:** re-run the gate when the delta touches code. When `git diff --stat <gated commit> HEAD -- src scripts tests crates Cargo.toml Cargo.lock` is empty, the delta is docs and memory only and the gated result still holds; then `git merge-base --is-ancestor experiments <branch>` and `git merge --ff-only` straight away, so the race is not lost again.

**Cost:** one extra full gate (about 11 minutes) per code delta. The box commit step (`CommitStands`, the compare-and-swap undo) copes with a peer commit; integration of a branch does not, and nothing queues it.

**Related:** `F-9` in `docs/trackers/tracker-organization-session-log.md` (the merge target moved four times).

**Closed 2026-11-21 (operator: 'ok'):** the rule is now in `docs/RELEASE.md`, section Integrating a Branch into a Moving `experiments` (landed at `0d508220d`). It adds a case this entry missed: a delta of documents only can still turn a test red (`b63b83109` changed only `docs/TAXONOMY.md`). No integration queue was built.
