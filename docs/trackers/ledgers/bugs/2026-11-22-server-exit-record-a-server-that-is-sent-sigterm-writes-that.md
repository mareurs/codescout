---
kind: entry
status: open
title: 'server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot failed once in the lean gate lane: no exit written within 10 s of SIGTERM, and it passes alone in 0.33 s'
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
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

**Root cause:** not found. What was read: the test file does not mention `memory`, `doc_ref`, `write_transaction` or `event_create` (`grep` over `tests/server_exit_record.rs`, empty), so the two fixes committed the same day (`ae9549968`, `fcf56da08`) are not on its path by name. Not measured: how long the exit write takes under load, and whether the test failed under load before those commits.

**Evidence:** the `FAIL` and `panicked at` lines above, from the lean lane log of 2026-11-22; the isolated `PASS [0.329s]` line from `cargo nextest run --no-default-features --test server_exit_record`.

**Fix:** none yet.

**Tests added:** none; this is a failing test, not a fix.

**Resume:** run the lean lane a few times on a loaded host and on a commit from before 2026-11-22, to see whether it fails there too. Then read what the server does between SIGTERM and the exit write, and decide whether the 10 s wait at `tests/server_exit_record.rs:142` is the cause or the server is slow to write.

## Now

Occurrences seen by the artifact-identity session (2026-11-22), all in ./scripts/gate.sh, all passing in isolation or on rerun:

- E5a gate run 3 or 4 on integration db5a0b044 (load average above 100), 10.653 s.
- Merge gate on c6f9596d0 (experiments 399f8f209 into integration/identity-e4-e8-20261117), DEFAULT lane only (LEAN passed it), 10.705 s, while a subagent ran cargo in the same worktree.

So the failure is not tied to one tree; both runs were under heavy parallel load. The companion test worktree_remove_script::the_worktree_remove_suite_passes failed once in the same E5a gate series (44.067 s).
