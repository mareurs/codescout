---
kind: entry
status: fixed-verified
title: with-slot.sh starts a compile with no memory check; earlyoom (--prefer rustc|cargo) then kills it with SIGTERM, and the exit shows as 101 or 143, not as a refusal
closed: 2026-12-21
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-21 inbox -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 5b880715-2b52-407d-8ea2-8d8b1de8e94b
severity: low
status_since: 2026-12-21
tool: run_command
---

No detail given.

## Closed

Fixed in 8fad7b44c, merged into experiments as 59ee89bd7 (not pushed). mem_floor_wait (scripts/slot-pool.sh) runs first in lease_gate_target, so with-slot.sh and gate.sh both wait while MemAvailable is under CODESCOUT_GATE_MEM_FLOOR_MB (default 6144), holding no slot, for at most CODESCOUT_GATE_MEM_WAIT_S (1800 s), then exit 2 with "nothing was run". Evidence for the cause: journal 2026-12-21 11:50:33, earlyoom SIGTERM to rustc (RSS 1717 MiB) of a with-slot.sh run; MemAvailable 2 GiB, swap 29/31 GiB, 11 rustc/clippy-driver processes. Tests: tests/gate-slot.sh case AL, 19 checks, 13 red before the change; suite 813 passed, 0 failed. Live: `CODESCOUT_GATE_MEM_FLOOR_MB=999999 CODESCOUT_GATE_MEM_WAIT_S=0 scripts/with-slot.sh true` on experiments read the real /proc/meminfo (16838M) and exited 2. Docs: docs/conventions/gate-ram-tier.md. Not covered: a build that starts above the floor can still be stopped when other builds grow later.
