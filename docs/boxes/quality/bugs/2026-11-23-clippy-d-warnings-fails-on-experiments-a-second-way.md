---
kind: entry
status: fixed
title: 'clippy -D warnings fails on experiments a second way: unnecessary_to_owned at tests/cli_box.rs:2172, from 6f875fe83'
closed: 2026-11-24
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-24 open -> fixed codescout:ff325b62-5287-4318-9995-60cd55853f6a'
related:
- '2026-11-23-clippy-d-warnings-fails-on-experiments-collapsible-match-at'
severity: medium
status_since: 2026-11-24
---

**Summary:** besides the `collapsible_match` in the linked entry, the clippy lane of `./scripts/gate.sh` fails on `experiments` with a second lint in a test target. Fixing the first alone leaves the lane red.

**Symptom:**

```
error: unnecessary use of `to_path_buf`
    --> tests/cli_box.rs:2172:9
2172 |         &outside.path().to_path_buf(),
     |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ help: use: `outside.path()`
error: could not compile `codescout` (test "cli_box") due to 1 previous error
```

It appears with `--features local-embed` and with `--no-default-features`.

**Reproduction:** `experiments` at `cf00ba117`: `scripts/with-slot.sh cargo clippy --workspace --all-targets --no-default-features -- -D warnings -A clippy::collapsible_match` (the allow hides the first error, which stops the lib before the test targets are linted). Found while gating branch `feat/bundled-folder-20261123`, which does not touch `tests/cli_box.rs` (`git diff --stat ddf222e55 HEAD -- tests/cli_box.rs` is empty).

**Root cause:** the last commit to touch the file is `6f875fe83` (feat(box): the writes read what the agent meant …, 2026-11-23). Not investigated beyond that.

**Evidence:** with both lints allowed (`-A clippy::collapsible_match -A clippy::unnecessary_to_owned`) the whole clippy lane (`--workspace --all-targets --features local-embed`) exits 0 on that branch, so these two are the only reds there.

**Fix:** not started. Use `outside.path()` as clippy suggests, in the session that owns `6f875fe83`.

**Tests added:** none.

**Resume:** fix this and the linked entry, then run the full clippy command of the gate in both configurations.

## Closed

Fixed by 80b659076 (patch-id 5330c9cef00d70c863fb815f859283218d9beb6d), "one needless to_path_buf goes". Verified 2026-11-24 on a clean HEAD 9d0fd2b61: clippy -D warnings is green in both lanes.
