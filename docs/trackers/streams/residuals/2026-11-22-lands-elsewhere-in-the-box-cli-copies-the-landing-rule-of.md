---
kind: entry
status: done
title: lands_elsewhere in the box CLI copies the landing rule of find_entry and no test ties the two
closed: 2026-11-22
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `lands_elsewhere` (`src/cli/boxes/write.rs`, line 808) copies the rule by which a title lands on one entry from `find_entry` (`src/memory/intent/boxes.rs`) into the CLI, and no test ties the two: the CLI refusal and the MCP answer can drift apart.

What would close it: give `box_now` and `box_edit` the entry id the CLI already resolved, which removes the copy. Until then, a table test: for each tie fixture, `lands_elsewhere(...)` is `None` exactly when `find_entry(title)` returns that row.

Two texts of `find_entry` are also wrong for the closed entries it searches: its `n =>` arm says "retitle or close all but one of them" for a tie of closed entries (the MCP route; closing an entry that is closed already does nothing for the tie), and its no-match text says "has no live entry titled" although closed entries were searched (`src/memory/intent/boxes.rs`, lines 832 and 852).

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Now

2026-11-22: since 64a328dec a close of a closed entry is refused on both routes, so the `find_entry` tie text 'retitle or close all but one of them' (`src/memory/intent/boxes.rs`, the `n =>` arm) is unworkable for a tie of closed entries: only retitling works.

## Closed

Fixed in 8a24b843e (patch-id 3d5d21b2e4967140fd21ed602f1f43a2061e54d5): a table test (`lands_elsewhere_agrees_with_the_search_of_the_box_functions_for_every_title_shape`) ties `lands_elsewhere` to `find_entry` through the test helper `title_lands_on`; `find_entry` words a tie of closed entries as "retitle all but one of them" and a miss as "has no entry titled", which is what it searched. The copy itself stays (the structural fix, giving `box_now` and `box_edit` the id the CLI resolved, is not done; the test catches a drift).
