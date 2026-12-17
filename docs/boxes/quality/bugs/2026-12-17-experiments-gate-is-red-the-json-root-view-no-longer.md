---
kind: entry
status: fixed
title: 'experiments gate is red: the --json root view no longer promotes a dead session''s scratch, and cli_box_scratch still expects it'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 open -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: high
status_since: 2026-12-17
---

**Summary:** `tests/cli_box_scratch.rs::the_json_root_view_carries_scratch_promoted` fails on `experiments` and fails the gate (`LEAN=100 DEFAULT=100`, one test in each lane). Commit `42e127958` ("versioned OSS boundary contracts (read-only JSON boxes ...)", merged in `d2721c2ff`) made a read-only `--json` box call skip `scratch::promote_dead` (`src/cli/boxes/mod.rs`, `skip_side_effects`). The test, from `f88a1ea43`, still expects the `--json` root view to promote the entries of a dead session's scratch box and to carry the line in `scratch_promoted`. Two intents conflict; nobody has said which one holds.

**Symptom:** `left: Null`, `right: Array [String("scratch: s-0: promoted 1, left open 0")]` at `tests/cli_box_scratch.rs:871`. The JSON of the view shows the scratch entry as `{"session":"s-0","open":1,"action":"listed"}`: it was listed, not promoted.

**Reproduction:** HEAD `71cd28e9c` on `experiments` (main checkout): `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_box_scratch -E 'test(the_json_root_view_carries_scratch_promoted)'` gives 0 passed, 1 failed in 0.14 s, with none of my branch's changes. A full gate of a branch cut from `d2721c2ff` fails the same test in both Rust lanes and passes all other tests (14555 of 14556, 14442 of 14443; Python 3480 passed).

**Root cause:** read from the diff of `42e127958`, not instrumented: `let promoted_lines = if skip_side_effects { ... } else { scratch::promote_dead(&args, &cwd, &session).await }`, where `skip_side_effects` is true for `is_read_only_json`. The contract of the new commit says a JSON read "must never auto-initialize repository state". Promoting a scratch entry writes entries into a box and runs git, so the two cannot both hold.

**Fix:** a decision, not made. Either (a) keep the contract: change the test to expect no promotion under `--json` (the line then comes from the first non-JSON root view), and say so in the contract of `42e127958`; or (b) keep the promotion: let `--json` promote and carry the line, and narrow the contract for this one side effect. Not checked: whether `tests/oss_boundary_contracts.rs` pins either behaviour.

**Tests added:** none; the existing test is the evidence.

## Closed

Fixed by `0d01c6d49` (merged `12487fc25`, not pushed). Decision (a), given by the operator through Broca: the contract of `42e127958` holds, a `--json` call is read-only.

**Correction of the root cause above.** The mechanism is not `skip_side_effects`: that flag is true only when `.codescout` is missing, and the test fixture has it. Verified at the bytes: `42e127958` added `&& !super::wants_json(args)` to `skeleton::is_bare_view` (`src/cli/boxes/skeleton.rs:26`), so `scratch::promote_dead` returns no line under `--json` in every repository, initialized or not. The sibling test in `tests/cli_box.rs` (`the_json_skeleton_view_carries_the_lines_in_one_object`) already says "`--json` read calls are strictly side-effect-free"; only the scratch test was left behind.

**Test.** `the_json_root_view_carries_scratch_promoted` became `the_json_root_view_lists_a_dead_scratch_box_and_promotes_nothing`. It asserts `scratch_promoted` is null, the scratch row is `listed` with `open` 1, the target collection stays empty, `git status` is clean, and the next call without `--json` promotes. Mutation: dropping `!wants_json` from `is_bare_view` fails it (the `--json` view then promotes). Green on HEAD; `cli_box_scratch` 16 of 16.

**Gate.** `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` (Python 3480 passed).

**Not done.** `tests/oss_boundary_contracts.rs` does not pin the scratch behaviour (no match for `promote` or `scratch`).
