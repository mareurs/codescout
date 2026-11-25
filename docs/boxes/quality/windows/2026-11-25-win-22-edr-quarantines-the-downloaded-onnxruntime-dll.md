---
kind: entry
status: mitigated
title: 'WIN-22: EDR quarantines the downloaded onnxruntime.dll'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-22
**Area:** build-install
**Since:** 2026-06-12
**Ref:** docs/manual/src/configuration/embeddings-edr-windows.md
**Old status:** mitigated
**Summary:** CrowdStrike quarantines the unsigned onnxruntime.dll that `local-embed*` downloads (file-level quarantine-on-write — same vector as WIN-18) → semantic search breaks on the VDI. Fix is config/build, no code: default build (drop local-embed*) + set [embeddings].url to the corporate OpenAI-compatible endpoint (RemoteEmbedder → zero ONNX on box) + reindex (dim change from 384-d local default).

`build-install` · **mitigated** · 2026-06-12 · `docs/manual/src/configuration/embeddings-edr-windows.md`
Same quarantine-on-write vector as WIN-18, breaking semantic search on the VDI. The fix is configuration, not code: default build, `[embeddings].url` pointed at the corporate endpoint, then reindex for the dimension change.
