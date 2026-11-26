---
kind: entry
status: live
title: What did the gate pool admit, how did each leased slot grow, and which build variants did a lease make?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- gate
---

**Measures:** **What the gate pool admitted, how each leased slot grew, and which build variants a lease made.** Every lease of the gate pool (`scripts/gate.sh`, `scripts/with-slot.sh`) writes a `lease` line, a `sample` line every 30 s and an `end` line. The RAM tier adds `admit` (what `ram_pool_fits` saw: the own slot, each other held slot as `slot:size_mb:need_mb`, `df` free, `mm_stat` left, the sum it needed), `make_room` and `ram_skip`. `scripts/gate-ram-evict.sh` adds `evict_scan` and `evicted` every 10 minutes

**Run:** `grep event=end ~/.local/state/codescout/gate-pool.log`; the file is `$XDG_STATE_HOME/codescout/gate-pool.log`, and `CODESCOUT_GATE_POOL_LOG` names another file or `off`; its own suites: `python3 -m pytest tests/test_gate_pool_log.py` and case Y of `tests/gate-slot.sh`. The script stays where it is: `scripts/slot-pool.sh` and `scripts/gate_runs.py` use it, and `tests/gate-slot.sh` and `tests/test_gate_pool_log.py` load it by path.

**Know before you run it:** **A size is the disk use of the slot tree in whole MiB, floored, with hard links counted once. A sample comes every 30 s (the first about 2 s in), so a peak between two samples is missed: `peak_own_mb` is the largest sample, not the largest size.** `cmd` is the command line of the process that holds the lease, not of the `cargo` or `rustc` it starts. `new_variants` lists only the workspace units (`codescout`, `codescout_embed`) whose fingerprint was written during the lease and still exists at its end. The log starts on 2026-11-21, so it says nothing about earlier ENOSPC episodes. A watcher killed with SIGKILL leaves a `lease` line with no `end` line. The log is not rotated. Checked once on 2026-11-21 on the RAM pool: a `sleep 70` lease wrote `admit`, `lease`, three `sample` lines and `end`, and no watcher outlived it. **Not checked: a lease that ends in an ENOSPC.**

**Row source:** [`scripts/gate_pool_log.py`](../../../../scripts/gate_pool_log.py)
