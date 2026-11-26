---
kind: entry
status: fixed
title: tracker_design advertises entry_collection for three archetypes whose writers refuse it
anchors:
- src/librarian/tools/tracker_design.rs sha256:34bab9c8a3013fd601691cecaeadab900a49838baefb111a7970c4d96a86f71c
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
- '2026-11-26 open -> fixed codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
status_since: 2026-11-26
---

**Summary:** `src/librarian/tools/tracker_design.rs` gives `"entry_collection"` to the archetypes `failure_table` (L174), `audit_issues` (L262) and `task_list` (L316). `create`, `update`, `augment`, `append_entry` and `update_entry` refuse every params write through `params_write_refusal` (`src/librarian/tools/params_refusal.rs`), so an agent that follows the archetype is refused.

**Symptom:** `doc create` with `augment.entry_collection` gives "<doc> keeps its entries in augmentation params, which codescout does not write; move the ledger into a box ...".

**Reproduction:** `librarian(action="tracker_design", archetype="task_list")`, then create a tracker with its `params_shape_example` and `entry_collection`. Same class as the constitution archetype, fixed in f5f960865 (the archetype text now points to `codescout box new constitution`).

**Root cause:** the params write path was closed without retiring the archetypes that describe it. Not verified: whether `tracker_design` should stay at all once every archetype maps to a box template.

**Fix:** decide per archetype: a box template (as `constitution`), or remove the archetype. Then drop `entry_collection` from `tracker_design`.

**Re-checked 2026-11-26** (HEAD `8835b631c`, reproduction subagent): still real. `entry_collection` is still advertised at lines 174, 262, 316 and 485 of the tracker-design text, and `create.rs:405` and `augment.rs:240` still refuse params writes. Only the constitution text was fixed (`f5f960865`).

**Resume:** decide with the operator whether `tracker_design` is retired or each archetype gets a template.

## Closed

Fixed in 7290b3630 (patch-id 77feca7321a3336c3b5f8c9e8994088c85d03d6c): `entry_collection` is removed from the four archetypes (`failure_table`, `audit_issues`, `task_list`, `constitution`); `no_archetype_advertises_an_entry_collection` keeps it out. `tracker_design` stays as a guide for trackers with prose entries; entries that repeat go into a box (`codescout box new <template>`).
