---
kind: entry
status: fixed
title: a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such failed once in the lean lane of the gate and passes alone
closed: 2026-11-26
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
- '2026-11-26 open -> landed codescout:anonymous'
- '2026-11-26 edited:unverified codescout:anonymous'
- '2026-11-26 landed -> fixed codescout:anonymous'
status_since: 2026-11-26
unverified: WITHDRAWN — The historical gate has no scan-duration trace. The installed smoke verifies the missing-owner case and the revised regression covers an explicit open-scan cutoff.
---

**Summary:** The test `tools::native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such` (`src/tools/native_provenance_fence/tests.rs:200`) failed once in a full `./scripts/gate.sh` run. It passes alone and in every other run seen. It reds the gate for the session that meets it.

**Symptom:** Lean lane, 2026-11-23, `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=100 DEFAULT=0`. The assertion at `tests.rs:200` failed with: `the child that kept the lock must be named: lock acquisition failed because the operation would block (the kernel records the lock as held by pid 4096551 (not running), shared; a process started inside a fenced call keeps the lock after the call ends)`. The message names a pid that is not running and does not contain `pid <child>`.

**Reproduction:** Failed again in the lean lane of a second full `./scripts/gate.sh` run the same day (about 12:00 UTC; `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=100 DEFAULT=0`, same assertion `tests.rs:200`). So far: 2 of 4 gate runs failed on it, and a lean-only `cargo nextest run --workspace --no-default-features` and the test alone passed. Not reproduced outside the gate. Same tree: the test alone (`scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such)'`) passed 1 of 1; the whole lean lane again (`cargo nextest run --workspace --no-default-features`) passed 13011 of 13011; the default lane of the same gate run passed; an earlier gate run the same day passed. HEAD at the failure: 8028e4bf9 plus an uncommitted change to `src/memory/intent/boxes.rs` that does not touch this module.

**Root cause:** Probable, one step not shown. `processes_with_open` (`src/tools/native_provenance_fence/holders.rs`) walks `/proc` in ascending pid order and stops after 400 ms. The child of the test is the newest process, so a time cut drops it first. `render` in the same file ignores `open_cut` when the `open` list is empty, so a cut that found nothing prints no "and more" and the message reads as a complete answer. Measured 2026-11-23: with the limit set to 1 ms (a local edit, reverted) the test fails with a message of the same shape as the gate's (`held by pid N (not running), shared`, no `open in` part). Not shown: that the walk took more than 400 ms in the gate. A walk of this machine's 1680 processes took 0.088 s with no load, so the gate would need a slowdown of about 5x. Not examined: whether the failing message was a cut or a miss for another reason. Earlier text of this field: The test starts `flock -s <lock> sh -c 'sleep 30 ... & echo $!'`, reads the child pid from stdout, then calls `Fence::try_acquire`, which must name the child. The failing message names another pid and marks it not running, so the lookup of the child that holds the descriptor did not find it in that run. Whether the cause is the test (a read of the child before it holds the lock, or a pid reuse) or the lookup is not known.

**Evidence:** The gate output above, lean lane, run of 2026-11-23 about 11:00 UTC. The gate ran with 6 sessions on one machine, in the RAM tier.

**Fix:** In part, `f1a36444c` (patch-id 60343f8bd216b5abb744487094495cb2ff8e5716). `render` now says a search that the time limit cut and that found nothing "stopped early and found none", and the test accepts that statement in place of the child, so a cut no longer reads as a complete answer and no longer fails the test. A miss with no such statement still fails it. The time limit and the ascending pid order stay as they were. With the limit at 1 ms (a local edit, reverted) the test failed before the change and passes after it. The first full gate run after the change was green on all four lanes (`LEAN=0`). Full gate runs since, all with `LEAN=0` and the test green: 3 (2026-11-23, after `f1a36444c`, `1275927fd` and `b43813292`). Before the change the test failed in 2 of 4 full gate runs.

**Additional evidence (2026-11-26):** On integration HEAD `2e5eea9eaa5376606d8b3d1e7112da70015fc764` over `671753da3`, the default lane failed at `tests.rs:208` while lean passed. This time the refusal named the surviving child (`sleep`) and another open descriptor, but lacked the expected `(not running)` owner description. The original failure was the preceding assertion about naming the child or signalling an early stop. A time-limit cut and a shared root cause remain unverified for this missing-owner symptom. Gate exits were FMT=0, CLIPPY=0, LEAN=0, DEFAULT=100 and PYTHON_LIGHT=0.

**Controlled reproduction (2026-11-26):** A live child inherited a shared flock from its exited parent. In three trials where the target row followed the first 8,192 bytes already read from `/proc/locks`, releasing unrelated locks before the rest of that read omitted the held row in all three trials. A fresh global read and the child's `fdinfo` still named the original parent in each trial. Three setup trials placed the target before the read boundary and were outside this comparison. The historical gate run lacks a kernel lock transcript.

**Fix:** The fallback reads `fdinfo` from matching open descriptors when the global listing has no owner. The descriptor scan has a time limit and deduplicates owner records.

**Tests:** The regression requires the exact exited parent PID once across two real inherited descriptors. Removing deduplication passed the original tests and failed the revised test when it reported the parent twice. Substituting the child's PID failed the original regression. The live assertion accepts an explicit scan cutoff when neither child was observed. The 18 fence tests and 20 stress iterations passed. The full integration gate passed.

**Resume:** Verify a refusal from an installed build with an inherited descriptor and an empty global owner result. A partially populated global result uses the existing lookup. If descriptor scanning reaches its deadline before finding an owner, the message currently lacks an owner-specific cutoff marker.

## Fix provenance

- **SHA:** `e1f9691ceccfc9fcc1d5245029d33166a89a42e2` (`experiments`)
- **patch-id:** `8870040bef9948feab57a79857d98f2e487449d9`
- **SHA:** `ab06352b2f55cfacf946a04752e230ce935e6d72` (`experiments`)
- **patch-id:** `91c7d462aac7db0e468098eefccf433654f2f632`

## Closed

Verified the installed Codescout binary at ~/.cargo/bin/codescout, build da27d731cac0fb49f275fd3dd1d24198b73240a8. Its revision contains both integrated commits. In two fresh MCP processes, a live child inherited a real exclusive flock from its exited parent in a scratch checkout. The refusal named the original parent and the child with normal procfs and with /proc/locks returning an empty view to the test process. The command body was blocked in both cases. Under the same empty view, the former build 62ad00474 named the child and omitted the original parent. The existing conversation still had the old MCP process mapped at the time of verification.
