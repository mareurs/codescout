---
kind: entry
status: superseded
title: A hot_view lib test still expects a bare name two boxes hold to be ambiguous, but the runtime box now wins it
anchors:
- src/cli/hot_view.rs sha256:17b537ea5824214610906c66fdd30dae3b8013d361a3ddf9c90c4b10109fa3ce
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 open -> superseded codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Summary:** `cli::hot_view::tests::an_address_shows_its_collection_and_a_shared_bare_name_names_both` fails on `experiments` since commit `b1c84a0bf` (feat(box): a bare collection name goes to the runtime box when it holds it). The test builds `quality/inbox` and `runtime/inbox`, asks for the bare name `inbox` and expects exit code 2 with both addresses. The runtime box now wins the bare name, so the call exits 0 and shows `runtime/inbox`.

**Symptom:** `src/cli/hot_view.rs:297`: `assertion left == right failed`, left 0, right 2, stdout `hot view: inbox (docs/boxes/runtime/inbox): 0 of 0 hot, 0 live. ...`. Fails in both nextest lanes (lean and default).

**Reproduction:** `cargo test --no-default-features --lib -- cli::hot_view::tests::an_address_shows_its_collection_and_a_shared_bare_name_names_both` at `experiments` `41e15ca02` (also seen in the gate of the E7c-1 branch merged with `experiments` `849b731fd`). The E7c-1 branch does not touch `src/cli/hot_view.rs` or the bare-name resolver; the peer commit changed the `tests/cli_box.rs` tests for the same rule in the same commit and left this lib test.

**Root cause:** the rule changed in `b1c84a0bf`; this test was not updated with it. Read from the git history of `src/cli/hot_view.rs` and `tests/cli_box.rs`, and confirmed by running the test.

**Fix:** make the test hold the name in two boxes that are not `runtime` (so the ambiguity still shows), and add a leg for the runtime box winning. The mutation note of the test says what to break.

## Closed

Duplicate of `2026-11-26-the-hot-view-ambiguity-test-uses-the-default-runtime-box`, which names the real cause (`DEFAULT_BOX = "runtime"` in `src/librarian/lifecycle/collection.rs`). The cause written here, commit `b1c84a0bf`, was read from git history and is not established. Confirmed on `experiments` `41e15ca02`: the test still fails (left 0, right 2).
