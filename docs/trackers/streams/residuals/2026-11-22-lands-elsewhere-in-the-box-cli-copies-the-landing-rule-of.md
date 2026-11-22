---
kind: entry
status: open
title: lands_elsewhere in the box CLI copies the landing rule of find_entry and no test ties the two
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `lands_elsewhere` (`src/cli/boxes/write.rs`, line 808) copies the rule by which a title lands on one entry from `find_entry` (`src/memory/intent/boxes.rs`) into the CLI, and no test ties the two: the CLI refusal and the MCP answer can drift apart.

What would close it: give `box_now` and `box_edit` the entry id the CLI already resolved, which removes the copy. Until then, a table test: for each tie fixture, `lands_elsewhere(...)` is `None` exactly when `find_entry(title)` returns that row.

Two texts of `find_entry` are also wrong for the closed entries it searches: its `n =>` arm says "retitle or close all but one of them" for a tie of closed entries (the MCP route; closing an entry that is closed already does nothing for the tie), and its no-match text says "has no live entry titled" although closed entries were searched (`src/memory/intent/boxes.rs`, lines 832 and 852).

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Now

2026-11-22: since 64a328dec a close of a closed entry is refused on both routes, so the `find_entry` tie text 'retitle or close all but one of them' (`src/memory/intent/boxes.rs`, the `n =>` arm) is unworkable for a tie of closed entries: only retitling works.
