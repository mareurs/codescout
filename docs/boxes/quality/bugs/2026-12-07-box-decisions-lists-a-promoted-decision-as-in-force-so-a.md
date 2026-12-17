---
kind: entry
status: fixed
title: box decisions lists a promoted decision as in force, so a decision promoted from a sprint box to adr counts twice
anchors:
- src/librarian/lifecycle/timeline/mod.rs sha256:b7d114b656293a2913508063fbe541c1c42dd22012c2298c943f342edf83e8bb
closed: 2026-12-07
created: 2026-12-07
entry_kind: bug
log:
- '2026-12-07 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 open -> landed codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 landed -> fixed codescout:75840d0b-294c-4395-8871-c0310db04460'
severity: med
status_since: 2026-12-07
---

**Summary:** `codescout box decisions` treats only `superseded` and `dropped` as ending a decision's force. A sprint box ends a decision as `promoted` (its readme: "It ends `promoted` to `adr`"), so a promoted decision is listed as in force in the sprint box and again in the box it went to. A decision promoted to a residual (taken out of force on purpose) also stays listed as in force. Readers affected: an agent reading `decisions`, and the external consumer, which reads `box decisions --json` as "what is in force".

**Symptom:** after promoting two decisions on 2026-12-07:
```
decisions: carbon-migration (docs/boxes/runtime/carbon-migration): 6 in force, 0 suspect, 0 hidden (superseded or dropped)
- [[2026-12-05-codescout-publishes-a-versioned-read-contract-for-box]] promoted since 2026-12-07, unanchored: ...
- [[2026-12-04-target-v2-workspace-dag-cs-core-to-feature-gated-cs-box-and]] promoted since 2026-12-07, unanchored: ...
```
The first one is also `accepted` in `knowledge/adr` as `2026-12-07-codescout-publishes-a-versioned-read-contract-for-box`, so the root view counts one decision twice.

**Reproduction:** HEAD `68fbce8f5`. `codescout box runtime/carbon-migration decisions`.

**Root cause:** `src/librarian/lifecycle/timeline/mod.rs:26-29`: the two end statuses are the constants `SUPERSEDED` and `DROPPED`; no other terminal status leaves force. Not checked: whether `done` should stay in force. A test pins a `done` decision as in force (`src/cli/boxes/timeline.rs`, the expected text "[[2026-11-02-moved]] done since 2026-11-02"), so `done` looks intended: a decision carried out stays in force.

**Fix:** open. Two readings, the second needs a ruling:
- `promoted` leaves force in the source box, because the decision lives on in the target, which the `**Promoted to:**` line names.
- Or the end statuses come from the readme (a status class), not from two constants. That touches the read contract (`READ_SCHEMA_VERSION`, [[2026-12-07-codescout-publishes-a-versioned-read-contract-for-box]]) only if a key set changes; hiding more rows does not change keys.

**Tests added:** none.

**Resume:** decide the reading; then a failing test in `src/librarian/lifecycle/timeline/tests.rs` with a `promoted` decision, and tell the external consumer if its History view counts change.

## Fix provenance

- **SHA:** `711fdc4890aaf3b9174d69f406f3e7d755e243e3` (`experiments`)
- **patch-id:** `71138bcab8504291b472678300af2793372055fb`

## Closed

Fixed in 711fdc489: `promoted` is a third ending (in_force, left_force_on), and a citer of a promoted decision is suspect with Ended::PromotedTo naming the `**Promoted to:**` target. Regression test: src/librarian/lifecycle/timeline/tests.rs a_promoted_decision_leaves_force_and_names_where_it_went (red on `assertion failed: !in_force(b)` before the fix). Verified with a binary built from the fix: carbon-migration 7 -> 5 in force; after repointing three citations, 0 suspect. `done` stays in force (pinned by an existing test). The external consumer skips timeline rows whose status is not superseded or dropped (../consumer/src/sources/history.ts:225), so a promoted decision shows only at its target there.
