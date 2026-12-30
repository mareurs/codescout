---
kind: entry
status: open
title: The gate defaults for 32 and 64 GB machines are computed, not measured; the desktop config can lose six lines
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-29
---

Since 8a2c04fda the slot count, the incremental slots, the memory floor and one build at a time follow MemTotal (`machine_ram_mb` in `scripts/slot-pool.sh`). Only the 125 GiB machine was measured.

- On the 64 GB laptop, before the RAM tier is trusted: do the go-live checks of `docs/conventions/gate-ram-tier.md` section 6 with the computed 3 slots. Read `MemAvailable` and the swap while a workspace build runs beside the usual programs.
- A 54 GiB laptop was measured on 2026-12-30 without the RAM tier (2615bb588): two builds at a time and a tree per checkout. The RAM tier itself is still not measured there.
- On the 32 GB laptop: `CODESCOUT_GATE_ONE_BUILD=1` in its `gate-pool.env` is now the default and can go.
- On the desktop: `CODESCOUT_GATE_RAM_SLOTS`, `_INCR_SLOTS`, `_MEM_FLOOR_MB`, `_GROWTH_MB`, `_COLD_MB` and `_CARGO_ENV` in `gate-pool.env` repeat the defaults (the floor is 12811 against 12288). They stay for now: 15 of 17 worktrees held an older `slot-pool.sh` on 2026-12-29, and that one falls to 2 slots without the lines. Remove them when no worktree has the older script.
