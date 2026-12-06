---
kind: entry
status: open
title: codescout index of a 4,684-file Python repo is killed at 4 GB and takes 13-21 min on 8-16 CPUs
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
severity: medium
status_since: 2026-12-06
---

**What happened:** On 2026-12-06, `codescout index -p /agno` (codescout 76794ee76, `--features local-embed`, default model `local:AllMiniLML6V2Q`, backend sqlite-vec) ran in the image of Harbor task `agno-agi__agno-8148` (4,684 tracked files):

| CPUs | Memory limit | Result | Wall time | cgroup `memory.peak` |
|---|---|---|---|---|
| 1 | 4 GB | `Killed` | 1,047 s | not read |
| 8 | 16 GB | 52,546 chunks added | 1,273 s | 16,785,125,376 B |
| 16 | 24 GB | 52,546 chunks added | 792 s | not read; `docker stats` showed 14.5 GiB |

That is about 41 chunks/s at 8 CPUs and 66 chunks/s at 16 CPUs. The 8-CPU run overlapped two Harbor trials on the same host.

**Caveat:** `memory.peak` and `docker stats` count page cache, so the 16.8 GB peak is not the process's own memory. The kill at 4 GB is the stronger signal, because the kernel reclaims page cache before it kills a process; I did not read the kernel log to confirm an OOM kill.

**Why it matters:** a Harbor trial gets 1 CPU and 4 GB, so the code-intel arm cannot build its index in the trial, and `search_by_description` returns nothing there. The eval kit now builds each index outside the trial (`prebuild_index.sh`). A user who opens a medium repository on a laptop meets the same cost.

**Not yet known:** which stage holds the memory (chunking, the embedder's batches, sqlite-vec writes), and whether 52,546 chunks for 4,684 files is the intended chunk count (`chunk_target=1200`).

**Evidence:** `/home/marius/work/claude/harbor-eval-data/index-probe-8cpu.log`, `index-logs/agno-agi__agno-8148.log`; [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]].
