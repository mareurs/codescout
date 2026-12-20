---
kind: entry
status: duplicate
title: scripts/with-slot.sh exits 2 at once when the disk pool is full, so each session hand-writes its own retry loop
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-20 inbox created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
- '2026-12-20 inbox -> duplicate codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: efe9e4c6-e149-4841-bca8-37df01d29fd8
severity: low
status_since: 2026-12-20
tool: with-slot.sh
---

Measured 2026-12-20 on this checkout with `CODESCOUT_GATE_POOL_MAX` at 2.

I ran `scripts/with-slot.sh cargo test --lib --no-default-features logging::tests` in a worktree. It printed `with-slot.sh: all 2 disk slots are held by other runs (CODESCOUT_GATE_POOL_MAX); nothing was run. Run again when one ends, or raise the setting` and exited 2 after 0 s. The run cost a turn, and the caller must poll for a free slot by hand.

`ps` at that moment showed two other sessions holding the slots (`box-check-key`, `box-across-branches`) and a third session already waiting in its own loop: `while :; do CARGO_BUILD_JOBS=2 scripts/with-slot.sh ...`. I wrote the same loop (`timeout 3000 sh -c 'while :; do ...with-slot.sh ...; rc=$?; [ $rc -ne 2 ] && exit $rc; sleep 30; done'`). The wait then took 17 min 43 s for a targeted test run, in a background job.

So the refusal is right (it keeps the pool small), but exit 2 with no wait makes every agent rediscover that 2 means "retry" and write the same loop. A `--wait [SECONDS]` flag (or `CODESCOUT_WITH_SLOT_WAIT`) on the script would give one call that waits its turn and then runs. Not verified: how often the pool is full; I saw it twice in one session, both while other sessions built.

## Closed

Duplicate of [[2026-12-19-with-slot-sh-refuses-with-exit-2-when-peers-hold-a-slot-and]] (inbox): same ask, a wait or a distinct exit code when with-slot.sh finds the disk pool full (scripts/slot-pool.sh:932-944, with-slot.sh:135 `lease_gate_target ... || exit 2`). Exit 2 is also the exit of other refusals (with-slot.sh:96,101,104,132), so a loop on 2 alone is ambiguous; the ask stays in the older entry.
