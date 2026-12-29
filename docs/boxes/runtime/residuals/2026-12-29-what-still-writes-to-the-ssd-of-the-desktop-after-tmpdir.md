---
kind: entry
status: open
title: 'What still writes to the SSD of the desktop after TMPDIR moved to tmpfs: old sessions, Langfuse, Qdrant, rust-analyzer'
created: 2026-12-29
direction: box
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
source: SSD writes, session e8ce5bac (2026-12-29)
status_since: 2026-12-29
---

**What:** on the desktop 57 GB went to the SSD in 15 minutes on 2026-12-29 (10:00 to 10:15): 1 GB was swap, 34 GB came from `user.slice`, 2.2 GB from `system.slice`. The rest is in no child cgroup (kernel threads such as the btrfs workers are there).

**Found and changed the same day (operator approved):** `TMPDIR` of the agent sessions was `~/.cache/cc-tmp` on the SSD, and now is the tmpfs `/tmp`: in `env` of `settings.json` of five Claude Code profiles, and for the service that hosts the agent terminals with a local systemd drop-in. `CLAUDE_CODE_TMPDIR` stays on disk. One whole test suite of another repository wrote 31 MB to the SSD instead of 1920 MB.

**Open:**
- Sessions and the codex app server that started before the change keep the old folder until they are restarted.
- Containers in those 15 minutes: ClickHouse of Langfuse 842 MB, `codescout-qdrant` 773 MB, MinIO of Langfuse 327 MB. The cause was not looked for.
- `rust-analyzer` wrote 1.3 GB in 100 s with its `cargo check` in this checkout: its target folder is on the SSD, outside the RAM tier. Turned off the same day with `checkOnSave = false`, for servers that start after 12:08; `target/debug` is still written for build scripts and proc macros.

**Method:** `io.stat` per cgroup and `/proc/<pid>/io` before and after. `write_bytes` of a process holds the writes of its ended children, so a codescout server shows the writes of the commands it ran (its own live threads: 7 of 5977 MB in 90 s).

**Second sample (2026-12-29 11:39 to 11:54, 900 s): 132 GB, more than before, but not comparable.** An operator backup ran in it: files of 46 GiB with a write time from 11:36 on stand in its staging folder on this SSD. About 24 GB was swap to the swapfiles (29.8 GB swapped out, 5.9 GB of it to zram0, which is full at 16 GiB). `user.slice` 105 GB, `system.slice` 4.6 GB (ClickHouse 2.1 GB, `codescout-qdrant` 1.7 GB). Eight of 12 hosted terminals still had the old `TMPDIR`. The mean load was 60 to 77.

Files over 512 KB that this window left on the SSD (the `find` hit its 100 s limit, so a lower bound, and a file that was replaced counts once):
- 5.3 GiB in the `target/` of `codescout.worktrees/mutation-slot-0`: `scripts/mutation-probe.sh` builds in the worktree, not in a RAM slot. **Fixed the same day (ce5261936):** a `cargo` command of a probe builds in a RAM slot. The same mutation, warm: 2590 MiB of files in that `target/` for each probe before, none after; 44 to 46 s before, 46 to 59 s after, 221 s for the first probe in a slot of another checkout (loaded machine). Worktrees with the older script still build on the SSD.
- 1.3 GiB in `.worktrees/memory-delete-store-warning/target`, 32 GiB in all (25 GiB incremental): `cargo` there ran without `with-slot.sh`, next to the `flycheck0` of rust-analyzer.
- Four `derived.db` of 0.23 GiB, one per checkout, at least once each.

The rest of the 105 GB is not assigned to a cause.

**Since 2026-12-29 one script sets the temp folder in all places of the machine, all six profiles included.**

**The script:** `ssd-writes-per-cgroup.py 900`, attached to this entry, prints the bytes for each cgroup, the total of the disk and the swap.

**Done when:** a 15-minute sample with no backup running and the old sessions restarted is in this entry, and each open point is fixed or accepted.
