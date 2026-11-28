---
kind: entry
status: fixed
title: 'tests/gate-slot.sh leaves its temp dir behind with only gate-pool.log in it, and cleanup prints ''rm: cannot remove ... Directory not empty'''
anchors:
- tests/gate-slot.sh sha256:0ba1e585fe54c8660a7ec34ca8b901deb53678278db1b3970c5a13cf53f4be62
closed: 2026-11-28
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:cfeaf372-e775-42c9-b3a4-8570ae02097f'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

## Summary

Every full run of `tests/gate-slot.sh` can leave `$TMPDIR/gate-slot-XXXXXX` behind. The `cleanup` trap runs `rm -rf "$WORK"` and prints `rm: cannot remove '.../gate-slot-XXXXXX': Directory not empty`. The leftover directory holds one file, `gate-pool.log` (about 1 MiB).

## Symptom

```
rm: cannot remove '/home/marius/.cache/cc-tmp/gate-slot-YvYW2v': Directory not empty
```

Printed at the end of a suite run, after `659 passed, 0 failed`. The exit code of the suite is 0.

## Reproduction

Observed on 2026-11-26 on ripper, `HEAD` b5a4df53b (the message also showed on the run before the change, at a02c71c6c). Run `bash tests/gate-slot.sh` and read the last lines. Not run on a clean `TMPDIR`, and not run again to count how often it happens.

## Root cause

Not established. Hypothesis, unchecked: a lease watcher (`gate_pool_watch`) or another background process still writes to `$CODESCOUT_GATE_POOL_LOG` (set to `$WORK/gate-pool.log` at the top of the suite) while `rm -rf` runs, so the directory is not empty when `rm` finishes. The leftover content, one `gate-pool.log` and nothing else, fits that, but it does not prove it.

## Evidence

- `~/.cache/cc-tmp` held 35 `gate-slot-*` directories on 2026-11-26 01:30 EET: 2 from 22 Nov, 23 from 23 Nov, 8 from 26 Nov. So it predates the 26 Nov change.
- Each is about 1 MiB; the 27 older than 00:59 on 26 Nov each hold exactly one file.
- Total about 35 MiB. The cost is small, but the directories never go away.

## Fix

Open. Candidates, none tried: stop the watchers before `rm -rf` in `cleanup`, or point `CODESCOUT_GATE_POOL_LOG` at `off` for the cases that do not read it.

## Tests added

None.

## Resume

Confirm the hypothesis: list the processes that hold `$WORK/gate-pool.log` open just before `cleanup` runs (`fuser` or `lsof`). Then choose a fix and add a check that no `gate-slot-*` directory remains after a suite run.

## Closed

Fixed in 2491e6295 (patch-id b290f7699731) on experiments, reviewed by an Opus reviewer and green in the gate: Root cause verified: the detached gate_pool_log.py lease watcher appends an `end` line up to ~1 s after its leader ends, and append() does mkdir(parents) plus O_CREAT. So when the suite's cleanup runs while a watcher is alive, the watcher recreates the removed $WORK (mode 755, only gate-pool.log ins
