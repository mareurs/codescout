---
kind: entry
status: done
title: Docker reported the whole GPU stack healthy for 15 hours while every inference request hung
closed: 2026-08-29
created: 2026-08-29
entry_kind: friction
status_since: 2026-08-29
archived: 2026-11-30
---

## F-2 — Docker reported the whole GPU stack healthy for 15 hours while every inference request hung

**Observed:** 2026-08-29 morning, earlier in the day than `F-1` and a **different
incident with the same symptom surface**. Read both before diagnosing a third.

**When:** `cargo test` ran past 900s with no test binary completing. Exactly 16
slow tests, all in `tools::memory::tests`, nothing else affected.

**Expected:** a dead or overloaded embedder, i.e. the shape `F-1` describes —
containers `Exited`, fixed by `docker compose up -d`.

**Got (measured):** the opposite. Every container read `Up 4 days (healthy)`.

- `curl -m 75` against `127.0.0.1:48081/v1/embeddings` → `HTTP 000`, zero bytes,
  full 75s elapsed. It accepted the TCP connection and never answered.
- `/health` on the same server → `HTTP 200 in 0.6ms`.
- `nvidia-smi` → 745 MiB / 6144 MiB used, 0% utilisation. Not memory pressure.
- `ps` → `1602 Zsl llama-server <defunct>` — the dense server was a **zombie**,
  ppid 1459 (its containerd shim), still holding 394 MiB of VRAM that the kernel
  could not reclaim.
- `docker restart` → *"container … PID 1602 is zombie and can not be killed."*
  `docker stop` on the sparse container → *"tried to kill container, but did not
  receive an exit event."* Both unkillable.
- `dmesg` → `NVRM: memmgrRestorePowerMgmtState_KERNEL: !!!!! Calling Resume on an
  active GPU or the previous Suspend call might have failed !!!!!` and
  `NV_ERR_INVALID_STATE from gpuStateLoad(...) @ gpu_suspend.c:281`, timestamped
  **2026-08-28 19:10:49**, preceded by three `NV_ERR_NO_MEMORY` faults and an
  assertion in `fbsr_gm107.c` (framebuffer save/restore).

The host suspended, the GPU's framebuffer save failed, and the driver refused to
restore state on resume. New CUDA allocations then hang inside the driver, which
is why `llama.cpp` stalls at `common_params_fit_impl: getting device memory data`
and why the processes become unkillable rather than crashing.

**The finding worth keeping is not the driver bug — it is that nothing said so
for 15 hours.** Docker's healthcheck hits `/health`, which returns a static
string and never touches CUDA, so it stayed green from 19:10 on 2026-08-28 until
10:24 the next morning. The reranker was checked only as a control and was
**also** dead (`HTTP 000` in 15s) while equally green. This is a self-validating
gate in the classic shape: it cannot fail in the broken world, and it does not
merely fail to fire — it actively reassures.

**Probable cause of the blind spot:** `/health` was chosen because it is cheap and
always available, which is exactly what makes it uninformative. A healthcheck that
would have caught this has to traverse the failing subsystem.

**Workaround:** none available without a reboot — the zombie's VRAM was
unreclaimable, so a module reload would also have failed with the device busy.
Stood up a CPU-only container on a free port (`--init`, `-ngl 0`,
`CUDA_VISIBLE_DEVICES=` empty) serving the *same* `CodeRankEmbed-Q4_K_M.gguf`, so
dim stayed 768 and the Qdrant index stayed valid. ~0.2s for a 16-input batch vs
~0.07s on GPU. Retired 2026-08-29 18:16 when the host rebooted; config restored to
`:48081` and the container removed.

**Severity:** high — every embedding-backed surface was silently dead for 15
hours, and the monitoring said otherwise.

**Status:** fixed-verified — resolved by the reboot; `:48081` re-measured healthy
at 0.07s for 16 inputs, dim 768.

**Valid:** dated 2026-08-29

True of that incident. The driver fault is cleared; the healthcheck blind spot is
**not** — nothing in `docker-compose.yml` changed.

**Rests on:** the `dmesg` NVRM lines and the zombie's `ps` state, not on the
container status, which was wrong throughout.

**Fix idea / Pointer:** ~~Two unclaimed, both one-line, both recorded in `ET-8`
Phase E~~ — **both DONE**, verified 2026-08-30 by re-reading `docker-compose.yml`
directly (not from this entry's own claim): `init: true` is present on
`dense-gpu`, `sparse-gpu` and `reranker-gpu`, each commented with a direct
reference to this entry; `dense-gpu`'s and `reranker-gpu`'s healthchecks now
POST to `/v1/embeddings` / `/v1/rerank` respectively (a 29x-slower real forward
pass vs `/health`'s 0.8ms latch-read, measured and commented inline). Landed in
`9360be99` ("fix(compose): healthcheck the inference path, not /health (T13,
T14)"), patch-id `47ca28a05d9e5b5fa962b4ba43b9b16d68b52a9d`
(`git show 9360be99 | git patch-id --stable`). A live `curl -X POST
.../v1/embeddings` re-check the same day returned a real 768-dim vector in
26ms — the fix is not just present in the file, it is currently doing its job.

1. ~~`init: true` on the llama.cpp compose services.~~ Done.
2. ~~Point the healthchecks at `/v1/embeddings`...~~ Done.

**Distinguishing this from `F-1`:** same surface, opposite state and opposite
remedy. `F-1` is containers **`Exited`** after a host reboot, fixed by
`docker compose up -d`. This is containers **`Up (healthy)`** and unkillable,
fixable only by a reboot. If a future session sees `Exited`, `F-1` applies. If it
sees `healthy` and requests hang, this does — and `docker ps` will be actively
misleading, so go to `curl` and `dmesg` first.

**Index row:** | F-2 | 2026-08-29 | high | monitoring | fixed-verified | Docker reported the whole GPU stack healthy for 15 hours while every inference request hung |
