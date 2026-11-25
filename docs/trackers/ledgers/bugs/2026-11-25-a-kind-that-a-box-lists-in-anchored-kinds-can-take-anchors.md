---
kind: entry
status: fixed
title: A kind that a box lists in anchored_kinds can take anchors, but no verb re-hashes or judges them, and the failure hint sends a law to reaffirm, which refuses it
anchors:
- src/memory/intent/decisions.rs sha256:f96da90397ab52853930aa93abc18f0f87ca937d1ec79a3c6e33e40fefcdafc2
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> fixed codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: medium
status_since: 2026-11-25
---

**Summary:** B2 (commit `642463daf`) lets an entry of any kind in `anchored_kinds` take anchors at `add`. Every later step still accepts `decision` only. `reaffirm` refuses any other kind, and `check` and `decisions` judge only decisions. So the anchors of a `law` are written and never refreshed or reported. The `laws` readme tells the agent to confirm a law with `codescout box laws reaffirm <entry>`; that verb refuses a law.

**Symptom:** `reaffirm` on an entry of kind `law` answers "`<key>` is an entry of kind `law`, and only a decision is reaffirmed" (`src/memory/intent/decisions.rs:555`). When the anchor write fails after the entry is filed, the refusal says "the decision `<key>` is filed, but its anchors are not written" with the hint `write them with: codescout box <box> reaffirm <key> --anchor <target>` (`decisions.rs:756-765`), a verb that then refuses the same entry.

**Reproduction:** read: `decisions.rs:555` (the kind check), `src/cli/boxes/timeline.rs` `judge_box_with` (judges entries of kind `decision` only, and returns nothing for a box that holds none), `decisions.rs:756-765` (the hint). Not run as a command, to keep a law of the repository unchanged; the review read each gate and the controller read them again.

**Root cause:** B2 opened the write gate (`ensure_box_anchors`, `file_decision`) and none of the readers or repairers of anchors. S2 delivers by the path of an anchor and does not need the hash, so delivery is not hurt; the staleness of a law's anchor is never reported, and the failure hint is a dead end.

**Evidence:** the Opus review of phase B, finding I3 (`docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`). The `laws` readme sentence that promised a suspect mark was corrected in `a7cd47257`; the instruction to `reaffirm` a law is still there.

**Fix:** none yet. Decide whether `reaffirm` accepts the kinds of `anchored_kinds` (re-hash the anchors, re-confirm the status, as for a decision) or whether the readme and the hint drop `reaffirm` for them. The first fits the readme of `laws` as written. Then make the failure hint name a verb that works.

**Tests added:** none.

## Fix provenance

- **SHA:** `dfbfd847f2f12233e431aa38bdce6a8bd0d2dbbe` (`experiments`)
- **patch-id:** `e0f47a0f7976cef469e6f0f2a8c21316e2f9eeaf`

## Closed

Fixed by `dfbfd847f`: `reaffirm` takes an entry of any kind the box lists in `anchored_kinds` (it re-hashes the anchors, confirms the status and adds the reason paragraph), refuses another kind with a sentence that names the kinds the box anchors, and the failure hint of an anchor write after `add` now names a verb that works for the kind. The `laws` readme instruction to confirm a law with `reaffirm` now works. Regression: `reaffirm_accepts_a_kind_the_box_anchors` and `reaffirm_refuses_a_kind_the_box_does_not_anchor_and_names_the_kinds` in `src/memory/intent/decisions.rs`. NOT built, by decision: `check` and `decisions` still judge only entries of kind `decision`, so a stale anchor of a law is not reported (S2 delivers by the path of an anchor and does not need the hash); it is listed in the residual of the deferred minors of this plan. Gate green 2026-11-25.
