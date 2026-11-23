---
kind: entry
status: done
title: 'Three edges of the box write verbs stay open after the reaffirm and close-hint fixes: the card''s exit-2 promise, the reaffirm repair text, and the pasteable form of a status change'
closed: 2026-11-23
created: 2026-11-23
direction: box
entry_kind: residual
log:
- '2026-11-23 open created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: closing of two residuals of the write verbs, 2026-11-23 (fixes 8028e4bf9 and 1fde7e562)
status_since: 2026-11-23
---

**Open.** Carried over from the residuals `reaffirm of a blocked or deferred decision past its revisit date` and `the hint of the closed-entry refusal omits extra.revisit_by`, which are closed by `8028e4bf9` and `1fde7e562`. None of the three is re-verified here; each is as its source entry worded it.

- The card says `Exit 2: refused, nothing written` (`CARD` in `src/cli/boxes/core.rs`), but a `supersede` that fails after the new decision was filed exits 2 after a write; its refusal names the new key and the repair. Reword the card or give that refusal its own exit. The card is 1045 of 1150 bytes, so a longer line fits.
- The `reaffirm` message after a failed status write (`src/memory/intent/decisions.rs`, `box_reaffirm_tracked`) says the anchors were re-hashed even when the entry had none, and always advises to repeat the call. The passed-`revisit_by` case no longer reaches it; another failure of the status step still does.
- On the command line the hint of the closed-entry refusal (`already_closed`, `src/memory/intent/boxes.rs`) is MCP syntax. It gives no pasteable form. The source entry asked for `codescout box <key> edit <entry> --old T --new T`, but `edit` changes the text, not the status. The pasteable form of a status change is the `codescout call doc` JSON; decide whether the hint names it.

What would close it: each of the three is fixed, or filed as `wontfix` with its reason.

## Closed

All three edges are done.

- **Exit contract.** A decision verb that fails after it wrote files now exits 1 and names the files; exit 2 stays "refused, nothing written". The card says both (`CARD` is 1084 bytes of 1150, measured with `codescout box <key> help | wc -c`: see the test `the_card_is_at_most_1150_bytes_and_names_every_core_verb`). `scripts/friction-probe.py` counts any exit other than 2 as a failure, so a partial write is no longer a refusal there. Eleven tests of the after-write paths changed from exit 2 to exit 1.
- **Reaffirm repair text.** `status_unconfirmed` (`src/memory/intent/decisions.rs`) says the anchors are re-hashed only when the entry had some, and tells the caller to fix what the reason names before the repeat (test `a_failed_status_step_says_the_anchors_are_rehashed_only_when_there_were_some`).
- **Pasteable form.** The hint of the closed-entry refusal gives `codescout call doc '{"action":"update","id":"…","patch":{"status":"…"}}'` and, for a blocked status, `"extra":{"revisit_by":"YYYY-MM-DD"}` in that object. The operator chose this form over a form that depends on the route.

- **SHA:** 1275927fd (experiments)
- **patch-id:** de65ef6fe882b1c59fccfd47a05ccd20ac2ccaa3

The two other hints that gave the MCP form `doc(action="update", …)` in `src/memory/intent/boxes.rs` (a closed entry that holds the key of a new one, and an entry longer than one `doc` read) were changed the same way in `b43813292` (patch-id d898dc8336a319ec0661b9c0301eb03eb910689b). Not looked for: other hints of the box code that name `doc(action=…)`.
