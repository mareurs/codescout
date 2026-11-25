---
kind: entry
status: open
title: 'WIN-5: LSP spawn timeout unbounded under EDR'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** WIN-5
**Area:** lsp
**Since:** 2026-06-09
**Ref:** docs/trackers/archive/vdi-reliability-session-log.md (F-3)
**Old status:** deferred
**Summary:** bounded LSP spawn timeout under EDR — spawn() is sync CreateProcessW, needs spawn_blocking; init handshake already bounded

`lsp` · **deferred** · 2026-06-09 · `docs/trackers/archive/vdi-reliability-session-log.md` (F-3)
`spawn()` is a synchronous `CreateProcessW` and needs `spawn_blocking`; the init handshake is already bounded.

**Valid:** dated 2026-06-09
