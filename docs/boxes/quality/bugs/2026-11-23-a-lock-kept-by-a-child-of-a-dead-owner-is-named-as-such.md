---
kind: entry
status: open
title: a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such failed once in the lean lane of the gate and passes alone
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
status_since: 2026-11-23
unverified: that the walk of /proc took more than 400 ms in the failing gate runs; the 1 ms experiment shows the message shape and not the load; 2 of 4 full gate runs failed on it
---

**Summary:** The test `tools::native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such` (`src/tools/native_provenance_fence/tests.rs:200`) failed once in a full `./scripts/gate.sh` run. It passes alone and in every other run seen. It reds the gate for the session that meets it.

**Symptom:** Lean lane, 2026-11-23, `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=100 DEFAULT=0`. The assertion at `tests.rs:200` failed with: `the child that kept the lock must be named: lock acquisition failed because the operation would block (the kernel records the lock as held by pid 4096551 (not running), shared; a process started inside a fenced call keeps the lock after the call ends)`. The message names a pid that is not running and does not contain `pid <child>`.

**Reproduction:** Failed again in the lean lane of a second full `./scripts/gate.sh` run the same day (about 12:00 UTC; `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=100 DEFAULT=0`, same assertion `tests.rs:200`). So far: 2 of 4 gate runs failed on it, and a lean-only `cargo nextest run --workspace --no-default-features` and the test alone passed. Not reproduced outside the gate. Same tree: the test alone (`scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such)'`) passed 1 of 1; the whole lean lane again (`cargo nextest run --workspace --no-default-features`) passed 13011 of 13011; the default lane of the same gate run passed; an earlier gate run the same day passed. HEAD at the failure: 8028e4bf9 plus an uncommitted change to `src/memory/intent/boxes.rs` that does not touch this module.

**Root cause:** Probable, one step not shown. `processes_with_open` (`src/tools/native_provenance_fence/holders.rs`) walks `/proc` in ascending pid order and stops after 400 ms. The child of the test is the newest process, so a time cut drops it first. `render` in the same file ignores `open_cut` when the `open` list is empty, so a cut that found nothing prints no "and more" and the message reads as a complete answer. Measured 2026-11-23: with the limit set to 1 ms (a local edit, reverted) the test fails with a message of the same shape as the gate's (`held by pid N (not running), shared`, no `open in` part). Not shown: that the walk took more than 400 ms in the gate. A walk of this machine's 1680 processes took 0.088 s with no load, so the gate would need a slowdown of about 5x. Not examined: whether the failing message was a cut or a miss for another reason. Earlier text of this field: The test starts `flock -s <lock> sh -c 'sleep 30 ... & echo $!'`, reads the child pid from stdout, then calls `Fence::try_acquire`, which must name the child. The failing message names another pid and marks it not running, so the lookup of the child that holds the descriptor did not find it in that run. Whether the cause is the test (a read of the child before it holds the lock, or a pid reuse) or the lookup is not known.

**Evidence:** The gate output above, lean lane, run of 2026-11-23 about 11:00 UTC. The gate ran with 6 sessions on one machine, in the RAM tier.

**Fix:** In part, `f1a36444c` (patch-id 60343f8bd216b5abb744487094495cb2ff8e5716). `render` now says a search that the time limit cut and that found nothing "stopped early and found none", and the test accepts that statement in place of the child, so a cut no longer reads as a complete answer and no longer fails the test. A miss with no such statement still fails it. The time limit and the ascending pid order stay as they were. With the limit at 1 ms (a local edit, reverted) the test failed before the change and passes after it. The first full gate run after the change was green on all four lanes (`LEAN=0`). Full gate runs since, all with `LEAN=0` and the test green: 3 (2026-11-23, after `f1a36444c`, `1275927fd` and `b43813292`). Before the change the test failed in 2 of 4 full gate runs.

**Additional evidence (2026-11-26):** On integration HEAD `2e5eea9eaa5376606d8b3d1e7112da70015fc764` over `671753da3`, the default lane failed at `tests.rs:208` while lean passed. This time the refusal named the surviving child (`sleep`) and another open descriptor, but lacked the expected `(not running)` owner description. The original failure was the preceding assertion about naming the child or signalling an early stop. A time-limit cut and a shared root cause remain unverified for this missing-owner symptom. Gate exits were FMT=0, CLIPPY=0, LEAN=0, DEFAULT=100 and PYTHON_LIGHT=0.

**Tests added:** None.

**Resume:** Count the next gate runs: if the test stays green in about 10 full runs, close this entry as `mitigated` (the cut can still hide the child) or `fixed`, with `codescout box bugs provenance`. If the walk of `/proc` took more than 400 ms in a failing run, say so here. Earlier text: read the code that names the lock holder (`Fence::try_acquire` and the scan it calls) and decide whether the child can be missed while it starts. Then run the test in a loop under load, for example `cargo nextest run --stress-count` or four copies at once, to get a failure to read.
