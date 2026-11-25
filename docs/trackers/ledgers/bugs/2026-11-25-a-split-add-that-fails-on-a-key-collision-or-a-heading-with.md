---
kind: entry
status: fixed
title: A split add that fails on a key collision or a heading with no slug leaves orphan child entries in the working tree
anchors:
- src/memory/intent/boxes.rs sha256:a7466cc0ab74c3788dc288dcac69aaaaad30bf8f9edd6bc397f53c3b23353760
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> fixed codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: medium
status_since: 2026-11-25
---

**Summary:** `file_split` (`src/memory/intent/boxes.rs`, task B3 of the repo-memories plan, commit `638af9741`) checks the section titles by their normalised text, but the entry keys come from slugs. Two headings that differ only in punctuation, a heading that slugs like the index title, and a heading with no ASCII letter pass the check and fail at the create. The children before the failing one are already written. An agent that adds a body over the cap in a `commit: new-entries` box meets a NOT DONE with exit 2 and untracked files.

**Symptom:** `NOT DONE — the split stopped after it wrote 2026-11-25-cache-policy, 2026-11-25-other-part: path exists: docs/trackers/ledgers/capped/2026-11-25-cache-policy.md; give another title, or update the entry that is there`, exit 2, and `git status` shows the written children untracked, with no index entry. The same add sent again is refused on the orphans (the live-title check). The hint "update the entry that is there" names a child of the failed split.

**Reproduction:** `docs/research/data/2026-11-25-phase-b-review/probe.sh` against a throwaway repo, cap 200 B: `PROBE_DIR=/tmp/p bash probe.sh a 'Cache policy' b-indexslug.txt 200` (index title `Cache policy`, a section `## Cache-policy`); `bash probe.sh b 'Notes' b-nonascii.txt 200` (a section `## 日本語`). Both reproduced on 2026-11-25 at the tip of `experiments`. Two sections `## A-B notes` and `## A B notes` also collide (run once in the review).

**Root cause:** the pre-write loop of `file_split` compares `normalise(title)`, which drops punctuation (`A-B notes` is `ab notes`); `naming::slug` turns every run of non-alphanumeric characters into `-` (both give `a-b-notes`) and gives no slug for a title with no ASCII letter or digit. `create_entry` fails on the second, after the earlier children exist.

**Evidence:** the Opus review of phase B, finding I1 (`docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`); the two probe runs above, repeated by the controller.

**Fix:** none yet. Compute the slug of the index title and of each section before the first write; refuse on a repeat, on an empty slug and on a key that a file of the folder already holds. One test per case, each asserting that the folder holds no new file after the refusal.

**Tests added:** none.

## Fix provenance

- **SHA:** `08a0b406e3dc1368b11ffccf5cd5b62e924389c6` (`experiments`)
- **patch-id:** `9c3fb72ee6847bb726fb3de0a78a00ca6809a875`
- **SHA:** `7135b4653759a558cf7f91f4e089e4397027faa6` (`experiments`)
- **patch-id:** `75df414b4dfb16401e3d6d224a4833dde9584eb5`

## Closed

Fixed by `08a0b406e` (a repeated key between sections, between a section and the index title or a live entry, and a heading with no slug are refused before the first write) and `7135b4653` (an index title with no slug, or with the key of a live entry, is refused before the first write). Regression: the tests `a_split_refuses_*_and_writes_nothing` in `src/memory/intent/boxes.rs`, each asserting that the folder holds the same files after the refusal; the probes `b-indexslug.txt` and `b-nonascii.txt` of `docs/research/data/2026-11-25-phase-b-review/` now print a refusal and leave `git status` clean. Still open, filed as deferred minors of the plan: a section whose key equals a terminal entry's key of the same day, and a name-style box with a reserved name (`## Readme`) still fail after the earlier children are written; the `after_writes` hint then names the written files. Gate green 2026-11-25.
