---
kind: entry
status: fixed
title: 'clippy -D warnings fails on experiments: collapsible_match at src/librarian/lifecycle/write.rs:626, from 53b2dff7f, so the gate is red for every branch'
closed: 2026-11-24
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-24 open -> fixed codescout:ff325b62-5287-4318-9995-60cd55853f6a'
severity: medium
status_since: 2026-11-24
---

**Summary:** `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` exits 101 on `experiments`, so `./scripts/gate.sh` ends with `CLIPPY=101` for any branch rebased on it. The other lanes (FMT, LEAN, DEFAULT, Python) are green.

**Symptom:**

```
error: this `if` can be collapsed into the outer `match`
   --> src/librarian/lifecycle/write.rs:626:17
626 |                 if fm.extra.remove("valid").is_some() {
627 |                     edited.push("valid".to_string());
628 |                 }
error: could not compile `codescout` (lib) due to 1 previous error
```

**Reproduction:** `experiments` at `cf00ba117` (also at `ddf222e55`): `scripts/with-slot.sh cargo clippy --workspace --all-targets --features local-embed -- -D warnings`. Found by the gate of branch `feat/bundled-folder-20261123` (rebased on `ddf222e55`); that branch does not touch the file (`git diff --stat ddf222e55 HEAD -- src/librarian/lifecycle/write.rs` is empty).

**Root cause:** `git log -L626,628` names `53b2dff7f` (feat(lifecycle): an edit of a field leaves an `edited:<field>` line in the entry log), 2026-11-23. That commit landed on `experiments` with the `Some(None) => { if … }` shape that clippy asks to collapse into a match guard. Not investigated further: why that commit's own gate did not catch it (a toolchain difference, or the lint not run in that lane) is open.

**Evidence:** the output above; the same lines are present at `experiments` tip `cf00ba117` (`git show experiments:src/librarian/lifecycle/write.rs | sed -n 622,630p`), and no commit after `ddf222e55` touches the file.

**Fix:** not started. Collapse the `if` into the match arm as clippy suggests: `Some(None) if fm.extra.remove("valid").is_some() => edited.push("valid".to_string()),` with the right fallthrough for `Some(None)` when nothing is removed; check the behaviour is unchanged by the lifecycle tests.

**Tests added:** none.

**Resume:** apply the fix in the owner session of `53b2dff7f`, then run the clippy command above.

## Closed

Fixed by b4fa9f26c (patch-id a57ac77c535123be7be554228914b2d16b8079ca). Verified 2026-11-24 on a clean HEAD 9d0fd2b61 in a detached worktree: cargo clippy --workspace --all-targets -- -D warnings is green with --features local-embed and with --no-default-features.
