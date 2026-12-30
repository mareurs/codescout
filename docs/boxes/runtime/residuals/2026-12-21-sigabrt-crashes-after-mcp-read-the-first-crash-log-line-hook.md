---
kind: entry
status: done
title: 'SIGABRT crashes: after /mcp read the first crash.log line; hook wiring not yet exercised on a real panic'
closed: 2026-12-30
created: 2026-12-21
entry_kind: residual
log:
- '2026-12-21 open created codescout:cde960ca-bd8c-487f-abf5-09e1a4cfa8c4'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

2026-12-20 21:05: instrumented release binary built from experiments (contains fd1ae9eac; string shutdown_started= present, symbols kept). Operator must run /mcp in each session to load it. I could not trigger a real panic to exercise the hook end to end (CLI broken pipe did not reproduce: exit 0 with head -c 1 and with | true); only the format function is unit-tested. After the next abort: grep crash.log for shutdown_started. true plus a BlockingTask frame = a leak site survives B1 (043bd240d); false = a mid-session cause. Still open: 3 cores with no crash.log line (pids 273682, 1702503, 2204945); CLI Broken pipe panic; the bug is not filed in quality/bugs; friction 2026-12-20-codescout-panics-at-shutdown... (session 10851a0e) says crash.log stays untracked in a worktree and a clean-worktree check refuses it; crash.log lines are now longer (backtrace). Worktree and branch sigabrt-crash-evidence are deleted (merged).

**Promoted from:** scratch box of session efe9e4c6-e149-4841-bca8-37df01d29fd8, entry 2026-12-20-sigabrt-crashes-after-mcp-read-the-first-crash-log-line-hook (moved by the root view of session cde960ca-bd8c-487f-abf5-09e1a4cfa8c4)

## Closed

The abort is fixed: [[2026-12-20-codescout-aborts-sigabrt-core-dump-when-a-thread-that]] closed after more than 26 h with no core on the rebuilt binary. The closed-pipe panic is fixed too, and the three cores without a line are their own open bug.
