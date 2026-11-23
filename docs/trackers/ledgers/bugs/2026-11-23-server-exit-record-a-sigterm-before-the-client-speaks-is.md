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
