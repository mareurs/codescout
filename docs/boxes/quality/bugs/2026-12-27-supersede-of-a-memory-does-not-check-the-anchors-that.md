---
kind: entry
status: fixed
title: Supersede of a memory does not check the anchors that another live memory holds
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 open -> taken codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 taken -> landed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 landed -> fixed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
severity: low
status_since: 2026-12-27
---

**Observed:** by reading the code. `codescout box core supersede <old> --anchor a.rs` files the new memory while another live memory of the box holds `a.rs`. `add --anchor a.rs` in the same box is refused with exit 2 and names the holder.

**Cause:** `box_supersede_tracked` (`src/memory/intent/decisions.rs`) gives `file_entry_in` no anchors, so `near_entries` has nothing to compare. The one check left, `check_judged_anchor_clashes_with_overlay` (`src/librarian/kg/hydrate.rs`), covers `decision`, `law` and `gotcha` only.

**Expected:** the check of `add`, with the replaced entries exempt.

## Fix provenance

- **SHA:** `0161bac19bf9cea4b3b8086455b86b75f92bb3b9` (`experiments`)
- **patch-id:** `b0ab643b84b91ee1c0a2b575bc459f5f17557216`

## Closed

`supersede` goes through the anchor check of `add`, with the replaced entries exempt. Regression test, red on the old code and green on the new: `a_held_anchor_of_a_memory_or_a_law_offers_supersede_and_binds_it` (`tests/cli_box.rs`).
