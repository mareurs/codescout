---
kind: entry
status: fixed
title: 'WIN-15: GPU probe spawned nvidia-smi at onboarding'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-15
**Area:** process-spawn
**Since:** 2026-06-09
**Ref:** 8ceb908f (experiments)
**Old status:** fixed
**Summary:** hardware GPU probe spawned nvidia-smi/rocm-smi at onboarding (sync CreateProcessW in 2s timeout that can't preempt a hung spawn → tokio-worker stall); now skipped on Windows unless CODESCOUT_GPU_PROBE set, via pure gpu_probe_enabled()

`process-spawn` · **fixed** · 2026-06-09 · `8ceb908f` (experiments)
A synchronous `CreateProcessW` inside a 2s timeout that cannot preempt a hung spawn, stalling a tokio worker; now skipped on Windows unless `CODESCOUT_GPU_PROBE` is set.
