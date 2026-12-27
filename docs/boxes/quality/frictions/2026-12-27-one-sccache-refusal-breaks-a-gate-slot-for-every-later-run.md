---
kind: entry
status: fixed-verified
title: 'One sccache refusal breaks a gate slot for every later run: cargo caches the failed rustc -vV in .rustc_info.json'
closed: 2026-12-27
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:8bae94c9-2d9c-42c0-b82e-cd6bd971a127'
- '2026-12-27 inbox -> fixed-verified codescout:8bae94c9-2d9c-42c0-b82e-cd6bd971a127'
severity: med
status_since: 2026-12-27
---

**Cause found 2026-12-27.** The refusal is a cached one. Cargo stores the result of `rustc -vV` in `<target dir>/.rustc_info.json`, a failed result too, and replays it without starting the wrapper. `slot-0/.rustc_info.json` (written 03:56:38) held one output with `"success": false` and this `sccache ... Connection refused` text; `slot-1` held only good ones.

**Seen:** two `scripts/with-slot.sh cargo test --test doc_tool_refs --test committed_paths` runs failed at once at 04:44 and about 05:00, each after its wait in the build queue. In between, `cargo test --lib` (which takes slot-1) compiled, and `sccache <rustc> -vV` from the shell answered. `sccache` pid 3647869 had listened on 4226 since 2026-12-25 08:14.

**It explains the open half of** `2026-12-21-with-slot-sh-cargo-fails-at-once-with-sccache-connection`: only the `sccache rustc -vV` of cargo itself failed, in 1 s, on every run, while sccache answered in the same lease; and `RUSTC_WRAPPER=` helped, because it changes the cache key. Not found: the one real refusal at 03:56 that was stored.

**Workaround:** `scripts/with-slot.sh --slot N sh -c 'rm "$CARGO_TARGET_DIR/.rustc_info.json"'`; cargo writes it again. Done for slot-0.

**Fix (proposal):** at a lease, `scripts/slot-pool.sh` removes `.rustc_info.json` when it holds `"success":false`, and says so in one line. One transient refusal then costs one run, not every run in that slot.

**Cost:** two waits in the queue (28 and 14 min) with no test run; any session that got slot-0 since 03:56 failed the same way.

**Promoted from:** scratch box of session 8bae94c9-2d9c-42c0-b82e-cd6bd971a127, entry 2026-12-27-with-slot-sh-cargo-fails-at-once-with-sccache-connection

## Closed

Fixed in 87091c973 on `experiments`: `slot_drop_failed_rustc` in `scripts/slot-pool.sh` removes `.rustc_info.json` at a lease when it holds a failed call, and says so in one line. Verified with `tests/gate-slot.sh` (R5b): 953 passed; with the call removed exactly the two new checks fail. Not found: why sccache refused the connection at 03:56; the fix only stops the replay.
