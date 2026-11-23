---
kind: entry
status: open
title: 'The hot view of a decision box is judged for one box only: the root count, the scope line and a failed load disagree with it'
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** Three gaps in the hot view's suspect flag:

- The root open view (`codescout box`) passes an empty suspect map for each collection (`src/cli/boxes/open.rs`, about line 363), so a suspect `done` decision is not counted: the root shows `2 hot` where `codescout box <key>` shows 3. Build the maps from one `load_all_decision_boxes` listing (76 ms measured) or file the gap in the bugs box.
- The hot-view `SCOPE` text says `this collection only; revisit and stale flags`, but a suspect flag is judged from citations in other folders. When `load_for_box` fails, `suspect_reasons` returns an empty map (`unwrap_or_default`) and the view shows no flag and says nothing. A negative result must name its scope (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`).
- A blocked or deferred decision with no `revisit_by` that is suspect is counted in `unclassified` and also listed as a hot Suspect entry (`src/librarian/lifecycle/hot_view.rs`, about lines 174-180), so the view contradicts itself.
