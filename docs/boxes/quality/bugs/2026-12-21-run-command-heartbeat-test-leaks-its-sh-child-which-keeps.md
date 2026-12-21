---
kind: entry
status: fixed
title: run_command heartbeat test leaks its sh child, which keeps the gate slot lock after the gate dies
closed: 2026-12-21
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
- '2026-12-21 open -> landed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 landed confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: med
status_since: 2026-12-21
---

**What happened:** the child `sh -c while [ ! -e '<tmp>/release-heartbeat-test' ]; do sleep 0.05; done` of the run_command heartbeat test (src/tools/run_command/tests.rs, near line 795) outlived a gate run that died before the test released it. Its parent became `systemd --user`, its temp folder was deleted, so the loop never ends. It inherits fd 10 -> `~/.cache/codescout-gate/slot-0.lock` and keeps slot-0 (13G) held.

**Effect:** `scripts/with-slot.sh` refuses every build: "the disk pool needs 24496M ... over the 11889M limit; no free slot is left to empty; nothing was run". One subagent lost about 40 minutes in 40 retries.

**Evidence (2026-12-21 ~10:30 UTC):** `ps -p 1041302` shows ppid 1038 (systemd --user), elapsed 27:49; `ls -l /proc/1041302/fd` shows `10 -> .../codescout-gate/slot-0.lock`; the folder `codescout-gate-tmp.kYqjnJ` no longer exists.

**Fix direction:** the test's child must not inherit the slot-lock fd (close-on-exec on the lease lock, or the test closes inherited fds), and the loop must end when its folder is gone (`while [ -d <dir> ] && [ ! -e <file> ]`) or have a deadline.

## Fix provenance

- **SHA:** `0549be1e6487291af07107b82da58173c04e8962` (`feat/wave-d-fixes`)
- **patch-id:** `c3575a07080f5838c584aafa24b1cfcf65e8e2f8`

## Now

Fixed in 0549be1e6 (src/tools/run_command/tests.rs): bounded the heartbeat sh loop by `[ -d <dir> ]` and a 600-iteration cap so an aborted test run cannot leave an immortal sh holding the slot lock. `run_command_heartbeat_emits_progress_text` passed in slot-0; clippy clean.

## Closed

Verified fix 0549be1e6: `run_command_heartbeat_emits_progress_text` passed in slot-0 (883/883 suite green, clippy clean), and live replay of the bounded `sh` loop (`[ -d <dir> ] && [ ! -e <release> ] && [ $i -lt 600 ]`) exited cleanly with code 0 in 0.167s after removing the temp directory. Fix provenance 0549be1e6 already recorded.
