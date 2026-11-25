---
kind: entry
status: in-force
title: Kotlin LSP Circuit-Breaker
anchors:
- docs/issues/archive/2026-04-24-find-symbol-kotlin-multi-session.md sha256:6646e348bf3106f9e192cd69a546153538b653903288eb67a75d15a42f7473f7
- docs/issues/archive/2026-05-30-cross-worktree-kotlin-jvm-shared-system-path.md sha256:ea0103450f41ed55de6957b9bdc1386ac9645fffe68ff6b5c8a29b7fc8e70b55
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- Symptom: `symbols(include_body=true)` fails with "LSP server for kotlin failed to start N times in Ns — circuit-breaker open" (`src/lsp/manager.rs`).
- Cause: the Kotlin LSP circuit-breaker trips when two codescout instances target the same Kotlin project concurrently (still reproducible: unverified). The server is `kotlin-lsp` (`src/lsp/servers/mod.rs`).
- Workaround: use `grep`.
- See `docs/issues/archive/2026-04-24-find-symbol-kotlin-multi-session.md` (lock contention, 8 s per-language budget) and `docs/issues/archive/2026-05-30-cross-worktree-kotlin-jvm-shared-system-path.md` (per-instance system-path fix). The circuit-breaker landed in `dc44ac3d`.
