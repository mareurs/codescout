---
kind: entry
status: open
title: server_exit_record a_sigterm_before_the_client_speaks_is_recorded_and_the_server_exits failed once in the lean lane of the gate and passes alone
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:30b4626b-16c3-4190-bae3-2ff1a5061a72'
severity: low
status_since: 2026-11-23
unverified: cause not read from the failing lane output
---

Seen 2026-11-23 in ./scripts/gate.sh (lean lane exit 100, TOTAL 597 s, Python lane running beside it). Run alone with `scripts/with-slot.sh cargo nextest run --no-default-features --test server_exit_record a_sigterm_before_the_client_speaks`: PASS in 2.3 s. The test sends the server stderr to Stdio::null(), so a log level cannot cause it. Not yet analysed; the lane output was not read for the failure text. Probable cause: a timing limit under the load of the parallel lanes.

## Now

Failure text, read from the lean lane of ./scripts/gate.sh on 2026-11-23 (pid 1106089, finished in 0.32 s):

    tests/server_exit_record.rs:222: a handled SIGTERM is a clean exit:
    ExitStatus(unix_wait_status(15)), slot {"pid":1106089,...,"session":null,"hook_at":null}

Status 15 means the server died of the signal, so no handler was installed when SIGTERM arrived. The test sends SIGTERM as soon as the slot file exists and assumes that the slot is published after the shutdown signals are registered (comment at lines 195-196). In this run that assumption did not hold. Run alone the test passes in 2.3 s, so the gap shows only under the load of the parallel gate lanes.

Not yet checked: the order of slot publication and signal registration in the server start path. Verify that order before changing the test or the server.
