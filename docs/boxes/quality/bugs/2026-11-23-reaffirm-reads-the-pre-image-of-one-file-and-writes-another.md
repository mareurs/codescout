---
kind: entry
status: fixed
title: reaffirm reads the pre-image of one file and writes another when a corrupt decision is named by a fragment that ties, or a live decision has an archived twin
closed: 2026-11-23
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> fixed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
status_since: 2026-11-23
---

**Summary:** `box <k> reaffirm <entry> --anchor T` in a batched box records the write against the wrong file in two cases, because `subject_rel` (src/cli/boxes/write.rs) and `locate_entry` (src/memory/intent/boxes.rs) resolved the subject in different orders. Affects the agent that reaffirms a decision whose `anchors` list does not read, or that has an archived twin.

**Symptom:** after the write, the pre-image was held for one file and the anchors went into another. The written file had no pre-image, so no record was made for it and the file stayed only on the printed commit line. No data was lost; the batched record was missing and nothing said so until commit `09b5bca6f` added the note `not recorded: <path> was not read before the write`.

**Reproduction (at `46fb958d3`, before the fix):**
- Tie: a batched box `k` holds the live decisions `2026-11-01-corrupt-x` and `2026-11-02-corrupt-y`, and the decision `2026-11-01-corrupt` whose `anchors` list is `["not an anchor"]`. Run `reaffirm corrupt --anchor src/a.rs`. `reaffirm_subject` ties on the parsed rows, falls back to the unparsed stem and returns the full stem `2026-11-01-corrupt`. `subject_rel` then runs `resolve` on that stem, which matches `2026-11-01-corrupt-x` as a fragment, so the pre-image is read for `-x`. `locate_entry` takes an exact unparsed stem before a fragment and writes `2026-11-01-corrupt.md`.
- Twin: a live `k/2026-11-01-a.md` and an archived `k/archive/2026-11-01-a.md` created later. `rows` lists both, newest first; the new `subject_rel` step 1 first took the archived row. The same note appeared for `2026-11-01-a.md`.

**Root cause:** two resolvers for one subject. `subject_rel` called `resolve` (fragment rules over live and archived rows) first; `locate_entry` takes the stem of a live entry, then the stem of an unparsed file outside `archive/`, then the fragment rules. Found by an Opus review of the branch and reproduced by a test run, not only by reading the code.

**Evidence:** the failing runs of 2026-11-23 printed `not recorded: docs/trackers/ledgers/k/2026-11-01-corrupt.md was not read before the write` and `not recorded: docs/trackers/ledgers/k/2026-11-01-a.md was not read before the write`.

**Fix:** `subject_rel` takes the order of `locate_entry`: a live entry whose file stem is the subject, then an unparsed file outside `archive/` with that stem, then `resolve`. Two commits: `c19f94fb1` (the tie) and `2be92c980` (the archived twin, found by the second review).

**Tests added:** `reaffirm_of_a_corrupt_decision_named_by_a_fragment_that_ties_records_that_file` and `reaffirm_of_a_live_decision_with_an_archived_twin_records_the_live_file`, both in src/cli/boxes/write.rs. Each failed before its fix.

## Fix provenance

- **SHA:** c19f94fb1dd708d72ef7aac3c560da1453f44f5e (experiments)
- **patch-id:** cc13da91440a55770fbce78f8fcb417f30552521
- **SHA:** 2be92c980750456fb7862197f4b1146958fb241a (experiments)
- **patch-id:** c0b6a0dfb406572c0961967aea289892c79d3475

**Resume:** none for the fix. Left over from the reviews: `EntryNode.key` is the lowercased stem and `locate_entry` compares the raw stem, so a mixed-case file name may be found by one and not the other (not shown to write a wrong file).

## Closed

Fixed on experiments by c19f94fb1 (the tie) and 2be92c980 (the archived twin), merged 2026-11-23. Each reproduction test failed before its fix and passes after it. The full gate was green on the rebased branch (FMT, CLIPPY, LEAN and DEFAULT all 0) before the merge. The provenance section was written by hand with the core `edit` verb, because `codescout box bugs provenance` refused every entry of the box that day (see the friction filed the same day).
