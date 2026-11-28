---
kind: entry
status: open
title: 'AMD GPU resets since 2026-11-23: evidence, research and the GFXOFF-off experiment'
created: 2026-11-26
entry_kind: note
log:
- '2026-11-26 open created codescout:52f2d9b1-0879-4c52-8283-0f343790ef0b'
status_since: 2026-11-26
topics:
- host-amd-gpu
---

**What:** The AMD GPU (RX 7700 XT / 7800 XT, Navi 32, amdgpu) resets repeatedly since 2026-11-23. A GFXOFF-off experiment runs at runtime. It was filed at 2026-11-26T11:30+02:00; the write happened a few minutes earlier (exact time not recorded). `GPU reset begin` count since 11:15 was 0 when filed. Root cause is not found.

**Why it matters:** Each reset kills GPU clients (llama-server, python-text-emb, Xwayland, thunderbird) and takes the AMD embedding stack down. The `codescout-sparse-amd` container stays `unhealthy` (HTTP 424) after a reset, because its python backend dies and the router keeps running, so Docker does not restart it. `codescout-dense-amd` restarts itself.

**Next step:** Count resets after a few days. If they continue, or at the next reboot: boot `linux-lts` 6.18.64, then drop `amdgpu.ppfeaturemask=0xffffffff`, then try `amdgpu.cwsr_enable=0`. One change at a time.

## Evidence (verified in session 2026-11-26)

- Boot -2 (2026-11-19..23): 0 resets, 0 ring timeouts. Boot 0 (from 2026-11-23 16:26, kernel 7.3.5-zen1-1-zen): 7 `GPU reset begin`, 10 ring timeouts, counted before the experiment.
- Incidents (local time): 2026-11-25 11:07, 17:45, 18:06; 2026-11-26 03:22, 10:03-10:04. Only the 10:03 one follows a suspend exit (2026-11-26 10:03:55). The suspend exit of 2026-11-25 09:24 was clean.
- Sequence in the log: `ring gfx_0.0.0 timeout`, then `MES failed to respond to msg=REMOVE_QUEUE`, then MODE1 reset, then `VRAM is lost due to GPU reset!`.
- Packages changed on 2026-11-23: linux-zen 7.3.4.zen2-2 -> 7.3.5.zen1-1, mesa and vulkan-radeon 26.2.7 -> 26.3.1-3, rocm-* 10.1-1 -> 10.1-2, rocm-llvm 10.1-3 -> 10.1-6. linux-firmware-amdgpu is 20261019-1 since 2026-11-04, so it did not change. The correlation with the update is in time only.
- Kernel command line: `amdgpu.ppfeaturemask=0xffffffff iommu=pt processor.max_cstate=1`. `cwsr_enable` is 1. The GPU also draws the desktop (kwin_wayland, plasmashell).
- The container `codescout-dense-amd` runs ROCm 7.0.0 inside; the host has ROCm 10.1.

## Research (no confirmed fix)

- CachyOS/linux-cachyos#1102: same log sequence on an RX 9070 XT (RDNA4), kernel 7.3.0-2..5, fine on 7.2.10. Open, 0 comments, last update 2026-10-24.
- Niko1221/Strata#6132: `amdgpu.cwsr_enable=0` removed a MES REMOVE_QUEUE crash for one user on a Radeon 780M (gfx1103). One case, other chip. Not tested here.
- nicejunjie/Strata-rdna3#22: hangs on gfx1100 linked by the authors to power-state transitions. A suspicion, not a proven cause.

## Experiments

1. `power_dpm_force_performance_level=high`: applied, then reverted to `auto`. It did not test the idea: with `high`, `pm_info` still showed SCLK 0 MHz at idle, and MCLK was already at its top level (1218 MHz) before the change.
2. GFXOFF off (active, until reboot): wrote 4 zero bytes to `/sys/kernel/debug/dri/1/amdgpu_gfxoff`. It read `01 00 00 00` before and `00 00 00 00` after. Idle SCLK then showed 76 MHz. No source read ties GFXOFF to this symptom; it is a hypothesis. Do not read this file with `cat` (it never reaches EOF); use `dd bs=4 count=1`.

Revert: `printf '\1\0\0\0' | sudo dd of=/sys/kernel/debug/dri/1/amdgpu_gfxoff bs=4 count=1`

Count resets since the experiment: `journalctl -k -b 0 --since "2026-11-26 11:15" | grep -c 'GPU reset begin'`

After every reset: `docker restart codescout-sparse-amd` and check `docker inspect codescout-sparse-amd --format '{{.State.Health.Status}}'`.

Evidence file: `.hidden/2026-11-26-amd-gpu-resets-since-2026-11-23-evidence-research-and-the/amdgpu-evidence.txt` of this collection (`codescout box runtime/runtime show 2026-11-26-amd-gpu-resets-since-2026-11-23-evidence-research-and-the --full` names it). It is kept on this machine only and is not committed: it holds the kernel command line (`root=PARTUUID=...`) and the boot ids. Copied 2026-11-28 from the scratchpad of session `52f2d9b1`.
