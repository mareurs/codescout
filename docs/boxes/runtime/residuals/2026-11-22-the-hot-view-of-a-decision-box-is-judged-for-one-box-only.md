---
kind: entry
status: done
title: 'The hot view of a decision box is judged for one box only: the root count, the scope line and a failed load disagree with it'
closed: 2026-11-26
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-26
---

**Open.** Three gaps in the hot view's suspect flag:

- The root open view (`codescout box`) passes an empty suspect map for each collection (`src/cli/boxes/open.rs`, about line 363), so a suspect `done` decision is not counted: the root shows `2 hot` where `codescout box <key>` shows 3. Build the maps from one `load_all_decision_boxes` listing (76 ms measured) or file the gap in the bugs box.
- The hot-view `SCOPE` text says `this collection only; revisit and stale flags`, but a suspect flag is judged from citations in other folders. When `load_for_box` fails, `suspect_reasons` returns an empty map (`unwrap_or_default`) and the view shows no flag and says nothing. A negative result must name its scope (`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`).
- A blocked or deferred decision with no `revisit_by` that is suspect is counted in `unclassified` and also listed as a hot Suspect entry (`src/librarian/lifecycle/hot_view.rs`, about lines 174-180), so the view contradicts itself.

## Closed

All three gaps are fixed in 33cb94411 (2026-11-27), each with a test that failed first.
The root view builds each collection's hot count from suspect_reasons, so a suspect terminal law counts in the root line as in the box (the_root_view_counts_a_suspect_terminal_law_as_hot_like_the_box_does: root said 1 hot, box 2). A judgement that fails is named: "(suspect flags not judged: <why>)" in the text and suspect_flags_not_judged in --json (a_hot_view_whose_flags_could_not_be_judged_says_so, with an unreadable entry file). A blocked or deferred entry with no revisit_by that a flag judged is no longer counted in unclassified (a_suspect_entry_with_no_revisit_by_is_listed_and_not_counted_as_unjudged). The scope line says that suspect flags also read the entries a collection cites in other folders.
Ruling on the third gap: the entry stays listed as suspect and leaves the unjudged count; the other choice (hide it) loses a real flag.
Cost not measured: the root view now judges every collection that holds a judged entry, one repository listing each. It took 0.74 s before; it was not timed after.
