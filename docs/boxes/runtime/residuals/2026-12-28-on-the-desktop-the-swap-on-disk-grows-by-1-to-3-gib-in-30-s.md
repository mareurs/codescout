---
kind: entry
status: blocked
title: On the desktop transparent hugepages set to always make the kernel swap to disk with 48 GiB of memory free
created: 2026-12-28
direction: box
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 edited:title codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 open -> blocked codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
revisit_when: the desktop has rebooted
source: RAM tier on demand, session e8ce5bac (2026-12-29)
status_since: 2026-12-29
---

**What:** on the desktop ("ripper") the swap in use on disk grows by 1 to 3 GiB in 30 s with 48 GiB or more of `MemFree`, so the swapfiles write to the SSD without a shortage of memory. This works against the reason for the RAM tier. First seen in the store bench of 2026-12-29 (0.2 to about 30 GiB of swap, about 15 GiB of it on disk, `MemAvailable` 59 GiB or more).

**Measured (2026-12-29 01:34 to 01:44, every 15 s):** `pswpout` rose by about 2.1 million pages (about 8.2 GiB) in bursts; zram0 (16 GiB) stayed full, so new swap goes to the swapfiles. `vm.swappiness=20`. `/proc/vmstat`: `compact_stall 66418`, `pgsteal_kswapd 247970080`, `pgsteal_direct 2861294`, `pgsteal_proactive 0`. Transparent hugepages `always`, defrag `defer+madvise`. No cgroup that existed then had reached a memory limit (`memory.events`: high 0, max 0).

**Cause (tested 2026-12-29 09:34 to 09:54, operator approved):** transparent hugepages set to `always`. Four blocks of 5 minutes, each with the same cold `cargo test --workspace --no-run` in the zram pool, a sample every 15 s:

| `transparent_hugepage/enabled` | Swapped out (`pswpout`, zram0 included) | Pages taken by kswapd | Hugepage faults | Build |
|---|---|---|---|---|
| `always` | 12.2 GB | 47.9 M | 167861 | 206 s |
| `madvise` | 0.6 GB | 19.9 M | 13977 | 238 s |
| `always` | 27.8 GB | 59.5 M | 116306 | 265 s |
| `madvise` | 0.9 GB | 22.2 M | 13217 | 216 s |

On `always` the bursts came with 29 to 64 GB of `MemFree` in most samples. Both `madvise` blocks went down to about 1 GB of `MemFree` (page cache) and swapped less. Swap on disk fell in both `madvise` blocks and rose in both `always` blocks. Peer builds ran too (mean load 20 to 45), so the build times show no difference. Blind spots: two blocks each, and `pswpout` does not split zram0 from the swapfiles. **Applied 2026-12-29 09:58 (operator approved):** `madvise` is set, and `/etc/tmpfiles.d/transparent-hugepages.conf` sets it at each boot.

**Still seen on `madvise` (2026-12-29 11:39 to 11:54):** 29.8 GB swapped out in 15 minutes, about 24 GB of it to the swapfiles, with an operator backup and up to five builds running; at 11:54 zram0 was full (16 of 16 GiB), the swapfiles held 24.4 GiB and `MemAvailable` was 59 GB. So `madvise` alone does not stop the swap to disk under a heavy load. The larger zram0 is the next step, and it was not measured yet.

**Done when:** `cat /sys/kernel/mm/transparent_hugepage/enabled` shows `[madvise]` after the next reboot, and `swapon --show` shows `/dev/zram0` at 48G. zram0 was full at 16G, so new swap went to the swapfiles; `/etc/systemd/zram-generator.conf` has `zram-size = 49152` since 2026-12-29 (operator approved).
