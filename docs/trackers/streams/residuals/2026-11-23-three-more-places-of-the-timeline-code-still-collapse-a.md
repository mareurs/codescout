---
kind: entry
status: open
title: Three more places of the timeline code still collapse a decision key that other files share, with no message
created: 2026-11-23
direction: box
entry_kind: finding
log:
- '2026-11-23 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus review of 08205b06f (timeline --entry plan-stem fix); the line numbers are the review's, not re-read by the controller
status_since: 2026-11-23
---

The fix for `timeline --entry` (a decision named like a plan) resolves a key to the one decision among the files that share it (`DocSet::decision_of`). The review found the same defect class in places outside that fix:

1. `supersedes_target_live` (src/librarian/lifecycle/timeline/mod.rs ~458) and the holder lookup in src/cli/boxes/timeline.rs ~635 still use `doc_of`. In `decisions` and `check`, an old decision that is still in force and whose key is also a plan stem is not reported as a live supersession target, with no message.
2. The start key of `timeline --entry`: `chain` looks the key up again (src/cli/boxes/timeline.rs ~878) although `resolve_entry` already found the decision. Two decisions in different boxes that share a key give a chain of just `[key]` and the key filter at ~881 lets the other box's rows through. This held before the fix. The silent stop at a key that names two decisions is now part of the contract (a unit test pins it), so the original complaint, no refusal and no file named, remains for that case. An archived and a live decision with one key is covered only through the two-box case.
3. `unique_paths` and `successor_paths` (src/librarian/lifecycle/timeline/load.rs ~252) skip a key that names several files. Under `load_for_box`, a successor in another box whose key is also a plan stem is never loaded. `timeline --entry` is not affected because it loads every box.

Fix direction: give each place the held document, or the same decision lookup; for 2, refuse an ambiguous key and name the colliding files, as `resolve_olds` does. Add a test for each. Not verified here: whether `assess` needs the lookup (the review says no: its citations may name plans, so ambiguity is a real reason there).
