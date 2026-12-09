---
kind: entry
status: dropped
title: Every augmentation in the catalog is gone
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-4 — Every augmentation in the catalog is gone

**REFUTED 2026-08-26 — nothing was lost.** This entry's heading is wrong; it is
kept unchanged so the reasoning stays findable and the correction visible.

**Valid:** dated 2026-08-26
**Status:** refuted

**Observed (2026-08-23):** `artifact(find, kind="tracker", augmented=true,
scope="repo")` returned zero rows, and `f2ecdd76a6189efb` — the T-N ledger
CLAUDE.md hard-codes — read `augmentation: null`.

**Refutation (2026-08-26), from the catalog's own columns.**
`f2ecdd76a6189efb`'s augmentation row carries `created_at =
2026-07-05T06:51:44Z` with an unbroken history, and `augmentation::upsert`
stamps `updated_at` on conflict but never `created_at` — so it cannot have been
re-inserted later wearing an old date. No codescout row is stamped 08-22/23/24,
which a restore would have stamped all at once; a 2026-07-12 backup holds 53
augmentations against today's 70; no codescout `worktree_registration` has ever
existed; and no restore was ever performed. Independently,
`docs/boxes/quality/bugs/2026-11-22-sdd-ledger-directory-and-this-work-stream-s-catalog-rows.md` records
`f2ecdd76a6189efb` alive with all 26 `T-N` rows on 2026-08-25 — two days after
the supposed loss.

**The mechanism note was true, and is worth keeping — it just was not what
happened.** Augmentation does live only in the catalog DB, has no on-disk form,
and is the one class of state `reindex` cannot rebuild, so a post-loss reindex
would report healthy and repair nothing. All correct; none of it evidence that a
loss occurred. A true mechanism is not a substitute for a measurement, and
supplying one is what made the conclusion feel established.

**What was actually wrong:** `docs/research/README.md` had no augmentation — one
tracker, not the catalog. Fixed 2026-08-26; the index renders.

**What produced the zero:** `find(augmented=true)` returned a bare count without
reporting how many augmentations the catalog held or which scope applied, so
"excluded by this query" and "destroyed" were indistinguishable. Fixed in
`a77a39a0` (patch-id `087f3d1d`) with two regression tests.

**Full record:**
`docs/issues/archive/2026-08-23-research-index-tracker-has-no-augmentation.md`

**Index row:** | F-4 | REFUTED — "every augmentation in the catalog is gone" was a false negative; one tracker was genuinely unaugmented | refuted |
