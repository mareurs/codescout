---
kind: entry
status: wontfix
title: server_exit_record a_sigterm_before_the_client_speaks_is_recorded_and_the_server_exits failed once in the lean lane of the gate and passes alone
closed: 2026-12-08
created: 2026-11-23
entry_kind: bug
last_observed: 2026-11-23
log:
- '2026-11-23 open created codescout:30b4626b-16c3-4190-bae3-2ff1a5061a72'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-08 zombie -> wontfix codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: low
status_since: 2026-12-08
unverified: cause not read from the failing lane output
---

Seen 2026-11-23 in ./scripts/gate.sh (lean lane exit 100, TOTAL 597 s, Python lane running beside it). Run alone with `scripts/with-slot.sh cargo nextest run --no-default-features --test server_exit_record a_sigterm_before_the_client_speaks`: PASS in 2.3 s. The test sends the server stderr to Stdio::null(), so a log level cannot cause it. Not yet analysed; the lane output was not read for the failure text. Probable cause: a timing limit under the load of the parallel lanes.

## Now

Failure text, read from the lean lane of ./scripts/gate.sh on 2026-11-23 (pid 1106089, finished in 0.32 s):

    tests/server_exit_record.rs:222: a handled SIGTERM is a clean exit:
    ExitStatus(unix_wait_status(15)), slot {"pid":1106089,...,"session":null,"hook_at":null}

Status 15 means the process died of the signal. The slot has no `exit` field, so `mark_exit_for_this_server` never ran.

Read, not run: in `server::run` (src/server.rs) the stdio arm calls `ShutdownSignals::install()` (line 3725) before `CodeScoutServer::from_parts` (3731), and `from_parts_with_env` is the only non-test caller of `Rendezvous::publish` (528). So a slot on disk does imply an installed handler, and the premise of the test comment holds. Nothing in the stop path signals the server itself (`killpg` is used only on child process groups).

Run alone the test passes in 2.3-2.5 s. Under a busy loop on every core (nproc processes), 100 of 100 runs passed (`cargo nextest ... --stress-count 100`), each in 2.3-2.5 s. The failing run took 0.32 s, so it did not behave like any passing run. Not reproduced.

Open: why the failing run was 8 times faster, and whether the slot it saw was written by this server. Next step: have the test record the time to the slot and read `SigCgt` of /proc/<pid>/status just before SIGTERM, so the next red names the cause.

## Closed

2026-12-08: not reproduced. 30 runs of the named test in a loop on the main checkout: 30 passed, 0 failed. The one earlier failure has no cause on record. Reopen with the failing output if it returns.
