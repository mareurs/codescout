---
kind: entry
status: done
title: 'BL-37: Kotlin warnings, workspace table and Custom Instructions cannot fit the channel'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-37
**Task:** Kotlin warnings / workspace table / Custom Instructions cannot fit the 2048-char instructions channel — ordering fixes the common case (shipped 30f3df81); the two oversized blocks need a new carrier
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-16-project-status-blocks-do-not-fit-the-instructions-channel]]
**Next:** 2026-08-21: closed as mitigated. Verified fit_dynamic_block is live and matches this entry's description. Asked the user whether to design a new carrier now vs defer — chose to defer rather than rush an MCP-surface architecture decision at the tail of an unrelated bug sweep. The interim fix (priority-tiered trimming, shipped 30f3df81) already prevents silent loss and fits the common case; the carrier decision for the two genuinely oversized blocks (Kotlin known issues, unbounded custom prompt) remains open, documented in the archived bug file.

### BL-37 — Kotlin warnings, workspace table and Custom Instructions cannot fit the channel
**open** — ordering fixed the common case; the two oversized blocks need a new carrier.
