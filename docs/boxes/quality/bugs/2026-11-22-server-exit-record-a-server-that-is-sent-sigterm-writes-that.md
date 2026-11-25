---
kind: entry
status: fixed
title: 'server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot failed once in the lean gate lane: no exit written within 10 s of SIGTERM, and it passes alone in 0.33 s'
closed: 2026-11-23
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-11-23 open -> fixed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
severity: low
status_since: 2026-11-23
unverified: 'the cause: not measured whether load alone delays the exit write, nor whether the test failed before 2026-11-22 under the same load'
---

**Summary:** `tests/server_exit_record.rs` `a_server_that_is_sent_sigterm_writes_that_into_its_slot` failed once in the lean nextest lane of `./scripts/gate.sh` and passed when run alone. It affects the gate: one red lane on a tree where the same test is green in isolation.

**Symptom:**

```
FAIL [  10.501s] (12312/12320) codescout::server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot
thread 'a_server_that_is_sent_sigterm_writes_that_into_its_slot' panicked at tests/server_exit_record.rs:142:5:
no exit written within 10 s of SIGTERM
```

In the same run the slowest tests took 21 s to 60 s, so the host was loaded (`Summary [  81.452s] 12320 tests run: 12319 passed (1 slow), 1 failed`).

**Reproduction:** seen once, on 2026-11-22, tree `220fe113a` (branch `experiments`), command `scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-fail-fast`. Not reproduced since:

- the same test alone (`cargo nextest run --no-default-features --test server_exit_record`): `PASS [0.329s]`, 4 of 4 tests pass;
- the default lane (`cargo nextest run --workspace`) afterwards: 12418 of 12418 pass;
- a full `./scripts/gate.sh` at tree `6a5e189e4`, later the same day: `LEAN=0 DEFAULT=0`, the lean lane 12325 of 12325 and the default lane 12423 of 12423 pass. So one failure in three full runs of the lean lane.

The gate run before it had `LEAN=100 DEFAULT=100`. Only the lean failure was read. Which test failed in the default lane of that gate run was not recorded, so it is not known to be this one.

**Root cause (measured 2026-11-23):** the server installs its SIGTERM handler late. In the stdio branch of `server::run` (`src/server.rs`), `serve(...).await` returns after the handshake, and only then does `tokio::select!` first poll `shutdown_signal()`, whose body calls `signal(SignalKind::terminate())`. A SIGTERM that arrives before that has its default action: the process dies by signal 15 and `mark_exit` never runs. The test sends SIGTERM right after the `initialized` notification, so on a loaded host it can arrive first, and the slot keeps `exit: null` until the 10 s wait ends. **Measured**, on the unmodified test at `583debaca` on a 64-CPU host: 0 of 30 runs failed with the host quiet; 14 of 60 (23%) failed with 128 busy loops; in a second loaded run 6 of 40 failed, and a diagnostic that printed `server.child.try_wait()` after the missed marker read `Ok(Some(ExitStatus(unix_wait_status(15))))` in all 6: the child was already dead by signal 15, and a server that had the handler would still be running. **Not shown:** whether a failure with another child state exists (none in the 6 diagnosed; the 14 failures of the first loaded run were not diagnosed). The two-writer race of `mark_exit` and the slot refresher is not the cause of these 6: a server that had handled the signal and lost its write would still be running (the client holds stdin open), and these children were dead by signal 15.
**Evidence:** the `FAIL` and `panicked at` lines above, from the lean lane log of 2026-11-22; the isolated `PASS [0.329s]` line from `cargo nextest run --no-default-features --test server_exit_record`.

**Fix:** none yet.

**Tests added:** none; this is a failing test, not a fix.

**Resume:** run the lean lane a few times on a loaded host and on a commit from before 2026-11-22, to see whether it fails there too. Then read what the server does between SIGTERM and the exit write, and decide whether the 10 s wait at `tests/server_exit_record.rs:142` is the cause or the server is slow to write.

## Now

Occurrences seen by the artifact-identity session (2026-11-22), all in ./scripts/gate.sh, all passing in isolation or on rerun:

- E5a gate run 3 or 4 on integration db5a0b044 (load average above 100), 10.653 s.
- Merge gate on c6f9596d0 (experiments 399f8f209 into integration/identity-e4-e8-20261117), DEFAULT lane only (LEAN passed it), 10.705 s, while a subagent ran cargo in the same worktree.
- 2026-11-23, gate on a clean detached worktree at experiments 5654565d2, DEFAULT lane only (LEAN passed), second run of that gate on that tree (the first died at link time with the RAM tier full). Seen only as the name in the GATE FAILURES block, so no duration is known; the Python lane ran beside the Rust lanes and another session ran a gate at the same time. Alone afterwards the test passed 11 of 11 (0.45 s to 0.47 s), on a quiet host, which a racy test also does.

So the failure is not tied to one tree; both runs were under heavy parallel load. The companion test worktree_remove_script::the_worktree_remove_suite_passes failed once in the same E5a gate series (44.067 s).

Another occurrence, 2026-11-23, session 5443bcbc: `./scripts/gate.sh` at tree `970827aa6` (experiments), lean lane only, 10.402 s; the default lane passed 13040 of 13040 and the lean lane failed this one test of 12942. The commit changes `src/cli/trackers.rs`, `src/librarian/tracker_migration/plan.rs` and their tests, none on the path of this test (`git diff --name-only`). Alone, in the lean flags, three times in a row: 4 of 4 pass in about 2.7 s. The other slow tests of that lane took 15 s to 52 s.

Another occurrence, 2026-11-23: ./scripts/gate.sh at E5c head fcd818e0f (branch feat/e5c-umbrella-status-20261122), lean and default lanes both, 10.38 s, panic at tests/server_exit_record.rs:142, under load from other sessions on this machine. The gate rerun on 47cbdba84 passed both lanes (13519 and 13617 tests), so the failure did not recur.

Another occurrence, 2026-11-23, session 8ad21061: the full gate in a worktree (commit 64191d39d), default lane only, 17.0 s, panic at tests/server_exit_record.rs:142; the lean lane passed it in 0.4 s. Then the two test binaries of that gate, run directly (experiment E16, 10 runs per cell): 3 failures in 80 runs, all with the same message. By cell: the change under test (CARGO_ENCODED_RUSTFLAGS set) 2 in 40, unset 1 in 40; quiet cells 2 in 40, cells with 32 busy loops added 1 in 40. So the failure does not follow that variable, and load of our own is not needed for it (the machine was not idle: other sessions ran). The rate on this machine is about 4 percent of runs of one binary, which is high enough that a gate with this test in two lanes fails about once in 12.

## Closed

Fixed on experiments by adc8912d1 (the stdio server registers SIGTERM, SIGHUP and SIGINT before it can answer initialize, through ShutdownSignals, and races serve() against them) and f493e1ba3 (a_sigterm_before_the_client_speaks_is_recorded_and_the_server_exits). Root cause, measured: the handler was installed when shutdown_signal() was first polled, after serve() returned; a SIGTERM before that had its default action, and the 6 diagnosed failures had the child dead by signal 15 with no exit in the slot. Measured with 128 busy loops on a 64-CPU host: the unmodified test failed 14 of 60 and 6 of 40 (0 of 30 quiet); with the fix it failed 0 of 100 (0 of 10 quiet). The new integration test passed 60 of 60 under the same load. Gate on the branch before the last rebase: Python, fmt, clippy, lean and default lanes green. A rerun on the final rebased tip (two unrelated Rust files had moved) was still running when the operator asked to merge; it ended green on that tip, which is the tree in experiments: Python 2,688 passed, fmt, clippy, lean and default lanes exit 0. **After the close, 2026-11-23: one red of the new test is unexplained.** The new integration test `a_sigterm_before_the_client_speaks_is_recorded_and_the_server_exits` failed once in the lean lane of another session's gate, with the server dead of signal 15 and no `exit` in its slot: the same signature as the original flake, in a run of 0.32 s. It is filed as [[2026-11-23-server-exit-record-a-sigterm-before-the-client-speaks-is]], with diagnostics added to the test (the time to the slot and the SigCgt mask before the signal). What this entry still holds: the measurements above (the original test failed 14 of 60 and 6 of 40 unmodified, 0 of 100 after the fix; the new test 0 of 60) and the code order (`ShutdownSignals::install` runs before `from_parts`, which is the only production caller of `Rendezvous::publish`, so a slot on disk implies an installed handler). What it does not hold: an explanation of that one red. Until that red is explained, "fixed" here means the measured flake is gone, not that no path can still end the server by SIGTERM before the handler is in place.

Known limits: a signal that arrives during from_parts is held until it returns
 (about 0.35 s quiet and 0.9 to 1.4 s loaded from start to the published slot); on non-unix targets only Ctrl-C is watched, so the window stays there (the lib compiles for x86_64-pc-windows-gnu; nothing was run on Windows); a SIGTERM before the stdio branch starts (Agent::new, heartbeat setup) still has the default action.
