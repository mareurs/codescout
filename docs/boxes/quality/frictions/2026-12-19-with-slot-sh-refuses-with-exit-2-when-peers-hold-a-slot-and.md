---
kind: entry
status: fixed-verified
title: with-slot.sh refuses with exit 2 when peers hold a slot and the disk is short, and offers no wait
closed: 2026-12-21
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-21 inbox -> fixed-verified codescout:cde960ca-bd8c-487f-abf5-09e1a4cfa8c4'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-21
tool: run_command
---

No detail given.

## Now

Measured 2026-12-20 on a machine restored after a reboot (two other sessions were compiling). `scripts/gate.sh` and `scripts/with-slot.sh` both refused at once, with the same text and exit status 2:

`the disk pool needs 65536M (slot sizes, and the growth 2 held slot(s) still owe at 32768M per cold build), over the 22507M limit (the budget CODESCOUT_GATE_DISK_BUDGET_MB, or the disk's free space less CODESCOUT_GATE_DISK_MIN_FREE_MB; CODESCOUT_GATE_DISK_COLD_MB); no free slot is left to empty; nothing was run`

`df` showed 41G free and, later in the same session, 38G, while the limit went from 22507M (`gate.sh`) to 21536M (`with-slot.sh`). Both slots were held by other sessions, so no slot could be emptied. The refusal is clear and it is right to protect the disk. What it lacks is a way to wait: the caller learns "not now" and has no verb for "when a slot frees". I did not raise `CODESCOUT_GATE_DISK_BUDGET_MB`, because that overrides the guard. Whether a wait belongs in the script or in the caller is a design choice for the owner of the slot pool.

Update 2026-12-20, after `ba14ad9e7` and `181eb908b` (merged into `experiments`, not pushed): the refusal now has two causes with two texts. `CODESCOUT_GATE_POOL_MAX` (default 2) refuses a third unnamed run at once, even when the disk has room, with "all 2 disk slots are held by other runs (CODESCOUT_GATE_POOL_MAX); nothing was run" (exit 2, event `pool_full` in the pool log). The disk budget refuses with the "needs … over the … limit" text this entry quotes; its default cold-build figure is now 16384 MiB. No wait was added: an agent still has to run again when a slot ends. Bug entries that cite the 65536M refusal describe the budget text, not the cap text; revisit them if a wait is built.

Seen again 2026-12-21 (bug sweep, targeted `cargo test --lib` in a worktree): `with-slot.sh` printed `the disk pool needs 32768M ... over the 18253M limit ... no free slot is left to empty; nothing was run` while `df` showed 27G free; two slots were held by peers. The caller piped the run through `tail`, so the shell saw exit 0 and the job reported success after 3 s: the refusal is only visible in the text, and the exit-2 contract does not reach a pipeline. Workaround: the module under test had no `crate::` dependency, so its file was symlinked into a one-file crate under `~/.cache` (serde_json only, offline) and run there (68 tests, clippy, rustfmt). A change in a module with crate dependencies has no such way out and waits for a slot.

Update 2026-12-21 (59ee89bd7): a lease now WAITS for memory (mem_floor_wait: MemAvailable under CODESCOUT_GATE_MEM_FLOOR_MB, up to CODESCOUT_GATE_MEM_WAIT_S, holding no slot). The disk budget and the POOL_MAX bound still refuse at once with no wait; mem_floor_wait is the pattern a wait for them could follow.

## Closed

Fixed in 7a37b55a6 (977f519fb): an unnamed disk lease that finds the pool full (CODESCOUT_GATE_POOL_MAX) or over the disk budget while a peer holds a slot now waits, holding no slot, for CODESCOUT_GATE_POOL_WAIT_S (default 1800; 0 = refuse at once), polling every CODESCOUT_GATE_POOL_POLL_S (default 10). The refusal is printed once, when the wait ends. A budget no peer can cure and a named slot still refuse at once. tests/gate-slot.sh case AM: 24 checks, 13 red before, 837 passed 0 failed after. Live check on experiments 2026-12-21: with two real peers holding the pool, `scripts/with-slot.sh true` printed "all 2 disk slots are held (CODESCOUT_GATE_POOL_MAX); waiting up to 1800s for a slot ... no slot held" and kept waiting (stopped by task id). Not pushed.
