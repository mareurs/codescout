---
kind: entry
status: done
title: timeline --entry drops the supersession chain silently for a decision whose key is also a plan file's stem
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-23
---

**Open.** `codescout box <box> timeline --entry <key>` calls `chain(set, key)` (`src/librarian/lifecycle/timeline/mod.rs`), which resolves the key with `set.doc_of(key)`. When the decision's key is also the stem of a plan or spec file, the index answers Many, `start` is None and the chain is just `[key]`: predecessors and successors vanish with no refusal and no file named. This is the class of defect that `assess` had (fixed in the final fix wave of the timeline work); `chain` was out of that wave's scope.

What would close it: hand `chain` the held `&Doc` as `assess` takes it, or refuse an ambiguous key naming the colliding files, as `resolve_olds` does. Add a test with a decision and a plan file that share a stem and a two-step chain.

Source files: `src/cli/boxes/timeline.rs` (`resolve_entry`, about line 811), `src/librarian/lifecycle/timeline/mod.rs` (`chain`).

## Closed

Fixed on experiments by 1bc4f4670 (timeline --entry follows a decision whose key is also a plan or spec stem: DocSet::decision_of picks the one decision a shared key names) and d41e03437 (Row::of keeps the box of a successor whose key is also a plan stem). Tests: lifecycle::timeline chain_follows_decisions_whose_keys_are_also_a_plan_files_stem, chain_stops_at_a_key_that_names_two_decisions, cli::boxes::timeline a_supersession_keeps_the_box_of_a_successor_whose_key_is_also_a_plan_stem, and cli_box timeline_entry_follows_a_chain_whose_keys_are_also_plan_file_stems.
