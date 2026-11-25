---
kind: entry
status: open
title: 'WIN-18: EDR quarantines freshly built unsigned binaries'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** WIN-18
**Area:** build-install
**Since:** 2026-06-09
**Ref:** session 2026-06-09 observation
**Old status:** open
**Summary:** CrowdStrike EDR quarantines freshly-built unsigned binaries: a 3-line hello-world test exe was deleted as malware seconds after rustc produced it. Large cargo outputs (codescout.exe, test deps) survive — ML heuristic targets tiny isolated PEs. Avoid throwaway standalone exes; spurious build/test-failure risk; AV unchangeable (target/ exclusion out of our control)

`build-install` · **open** · 2026-06-09 · session 2026-06-09 observation
CrowdStrike deleted a 3-line hello-world exe as malware seconds after rustc wrote it. Large cargo outputs usually survive — the heuristic was believed to target tiny isolated PEs, but 2026-09-01 reproduced the same deletion against 6 substantial (8-11MB) cargo-test integration binaries while similarly-sized siblings built moments apart survived, so file size alone does not predict it; see `docs/issues/2026-09-01-vdi-endpoint-protection-quarantines-six-freshly-linked-test-binaries.md` for the full evidence. Avoid throwaway standalone exes. Distinct from WIN-35's CyberArk vector: this one *deletes* the file, CyberArk *denies execution*.
