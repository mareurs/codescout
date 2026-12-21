---
kind: entry
status: open
title: run_command heartbeat test leaks its sh child, which keeps the gate slot lock after the gate dies
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
severity: med
status_since: 2026-12-21
---

**What happened:** the child `sh -c while [ ! -e '<tmp>/release-heartbeat-test' ]; do sleep 0.05; done` of the run_command heartbeat test (src/tools/run_command/tests.rs, near line 795) outlived a gate run that died before the test released it. Its parent became `systemd --user`, its temp folder was deleted, so the loop never ends. It inherits fd 10 -> `~/.cache/codescout-gate/slot-0.lock` and keeps slot-0 (13G) held.

**Effect:** `scripts/with-slot.sh` refuses every build: "the disk pool needs 24496M ... over the 11889M limit; no free slot is left to empty; nothing was run". One subagent lost about 40 minutes in 40 retries.

**Evidence (2026-12-21 ~10:30 UTC):** `ps -p 1041302` shows ppid 1038 (systemd --user), elapsed 27:49; `ls -l /proc/1041302/fd` shows `10 -> .../codescout-gate/slot-0.lock`; the folder `codescout-gate-tmp.kYqjnJ` no longer exists.

**Fix direction:** the test's child must not inherit the slot-lock fd (close-on-exec on the lease lock, or the test closes inherited fds), and the loop must end when its folder is gone (`while [ -d <dir> ] && [ ! -e <file> ]`) or have a deadline.
