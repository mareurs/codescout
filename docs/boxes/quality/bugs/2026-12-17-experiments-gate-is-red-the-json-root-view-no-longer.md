---
kind: entry
status: open
title: 'experiments gate is red: the --json root view no longer promotes a dead session''s scratch, and cli_box_scratch still expects it'
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: high
status_since: 2026-12-17
---

**Summary:** `tests/cli_box_scratch.rs::the_json_root_view_carries_scratch_promoted` fails on `experiments` and fails the gate (`LEAN=100 DEFAULT=100`, one test in each lane). Commit `42e127958` ("versioned OSS boundary contracts (read-only JSON boxes ...)", merged in `d2721c2ff`) made a read-only `--json` box call skip `scratch::promote_dead` (`src/cli/boxes/mod.rs`, `skip_side_effects`). The test, from `f88a1ea43`, still expects the `--json` root view to promote the entries of a dead session's scratch box and to carry the line in `scratch_promoted`. Two intents conflict; nobody has said which one holds.

**Symptom:** `left: Null`, `right: Array [String("scratch: s-0: promoted 1, left open 0")]` at `tests/cli_box_scratch.rs:871`. The JSON of the view shows the scratch entry as `{"session":"s-0","open":1,"action":"listed"}`: it was listed, not promoted.

**Reproduction:** HEAD `71cd28e9c` on `experiments` (main checkout): `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_box_scratch -E 'test(the_json_root_view_carries_scratch_promoted)'` gives 0 passed, 1 failed in 0.14 s, with none of my branch's changes. A full gate of a branch cut from `d2721c2ff` fails the same test in both Rust lanes and passes all other tests (14555 of 14556, 14442 of 14443; Python 3480 passed).

**Root cause:** read from the diff of `42e127958`, not instrumented: `let promoted_lines = if skip_side_effects { ... } else { scratch::promote_dead(&args, &cwd, &session).await }`, where `skip_side_effects` is true for `is_read_only_json`. The contract of the new commit says a JSON read "must never auto-initialize repository state". Promoting a scratch entry writes entries into a box and runs git, so the two cannot both hold.

**Fix:** a decision, not made. Either (a) keep the contract: change the test to expect no promotion under `--json` (the line then comes from the first non-JSON root view), and say so in the contract of `42e127958`; or (b) keep the promotion: let `--json` promote and carry the line, and narrow the contract for this one side effect. Not checked: whether `tests/oss_boundary_contracts.rs` pins either behaviour.

**Tests added:** none; the existing test is the evidence.
