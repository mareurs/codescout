---
kind: entry
status: mitigated
title: 'WIN-16: jobs=64 oversubscribed the 4-core VDI'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-16
**Area:** build-install
**Since:** 2026-06-09
**Ref:** 20aa7df3 (experiments)
**Old status:** mitigated
**Summary:** windows-gnu (MinGW), not MSVC: jobs=64 caused 16x oversubscription on the 4-core VDI (64 EDR-taxed rustc on 4 cores); removed the hardcoded cap so cargo auto-detects logical CPUs. lld fast-linker deferred (bundled-lld link on windows-gnu unverified + fresh-binary EDR quarantine risk — WIN-18)

`build-install` · **mitigated** · 2026-06-09 · `20aa7df3` (experiments)
64 EDR-taxed rustc processes on 4 cores; the hardcoded cap is gone so cargo auto-detects. The lld fast linker stays deferred — unverified on windows-gnu, plus WIN-18 quarantine risk.
