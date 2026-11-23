---
kind: entry
status: open
title: 'Three edges of the box write verbs stay open after the reaffirm and close-hint fixes: the card''s exit-2 promise, the reaffirm repair text, and the pasteable form of a status change'
created: 2026-11-23
direction: box
entry_kind: residual
log:
- '2026-11-23 open created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: closing of two residuals of the write verbs, 2026-11-23 (fixes 8028e4bf9 and 1fde7e562)
status_since: 2026-11-23
---

**Open.** Carried over from the residuals `reaffirm of a blocked or deferred decision past its revisit date` and `the hint of the closed-entry refusal omits extra.revisit_by`, which are closed by `8028e4bf9` and `1fde7e562`. None of the three is re-verified here; each is as its source entry worded it.

- The card says `Exit 2: refused, nothing written` (`CARD` in `src/cli/boxes/core.rs`), but a `supersede` that fails after the new decision was filed exits 2 after a write; its refusal names the new key and the repair. Reword the card or give that refusal its own exit. The card is 1045 of 1150 bytes, so a longer line fits.
- The `reaffirm` message after a failed status write (`src/memory/intent/decisions.rs`, `box_reaffirm_tracked`) says the anchors were re-hashed even when the entry had none, and always advises to repeat the call. The passed-`revisit_by` case no longer reaches it; another failure of the status step still does.
- On the command line the hint of the closed-entry refusal (`already_closed`, `src/memory/intent/boxes.rs`) is MCP syntax. It gives no pasteable form. The source entry asked for `codescout box <key> edit <entry> --old T --new T`, but `edit` changes the text, not the status. The pasteable form of a status change is the `codescout call doc` JSON; decide whether the hint names it.

What would close it: each of the three is fixed, or filed as `wontfix` with its reason.
