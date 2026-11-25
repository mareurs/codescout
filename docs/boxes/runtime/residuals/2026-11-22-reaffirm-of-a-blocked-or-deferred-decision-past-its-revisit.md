---
kind: entry
status: done
title: reaffirm of a blocked or deferred decision past its revisit date fails after the anchors were re-hashed, and the card says a refusal wrote nothing
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-23
---

**Open.** Failure edges of the write verbs:

- `reaffirm` of a `blocked` or `deferred` decision whose `revisit_by` has passed fails at the status step after `set_anchors` re-hashed. The hint says repeat the call, and the repeat fails the same way (`src/memory/intent/decisions.rs`, `box_reaffirm`). Check the status step first, or name `edit` with a new `revisit_by`.
- The card says `Exit 2: refused, nothing written` (`CARD` in `src/cli/boxes/core.rs`), but a `supersede` that fails after the new decision was filed exits 2 after a write; its refusal names the new key and the repair. Reword the card or give that refusal its own exit.
- The `reaffirm` message after a failed status write says the anchors were re-hashed even when the entry had none, and always advises to repeat the call.
- The `CARD` is 1045 of 1150 bytes (measured 2026-11-23 with `codescout box <key> help | wc -c`; the cap is in `core.rs` and its test), so a core verb still fits. The 799 of 800 that this entry gave first was out of date.

## Closed

The first point is fixed: `reaffirm` of a blocked or deferred decision whose `revisit_by` has passed is refused before the anchors are written, and the hint names the `edit` that moves the date. A test holds it (`reaffirm_of_a_blocked_decision_past_its_revisit_date_is_refused_before_any_write`, `src/memory/intent/decisions.rs`).

- **SHA:** 8028e4bf9 (experiments)
- **patch-id:** 3f5b2cfae31862d2aefea35201437e13e0cd5989

The card size of this entry was measured again: 1045 of 1150 bytes, not 799 of 800. The other two points (the card's exit-2 promise and the repair text) move to [[2026-11-23-three-edges-of-the-box-write-verbs-stay-open-after-the]].
