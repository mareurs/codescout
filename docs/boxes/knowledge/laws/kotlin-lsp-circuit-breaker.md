---
kind: entry
status: in-force
title: Kotlin LSP Circuit-Breaker
anchors:
- docs/issues/archive/2026-04-24-find-symbol-kotlin-multi-session.md sha256:5cd0f9f0f679f10cf9e641599eec03d7c5e007269fd8e7af4707176143c8a79f
- docs/issues/archive/2026-05-30-cross-worktree-kotlin-jvm-shared-system-path.md sha256:a52f533e2f26b7d38cd1eac6087256852357d2d2487b0d9f1985bdbe9d808340
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-21
status_since: 2026-12-21
---

- Symptom: `symbols(include_body=true)` fails with "LSP server for kotlin failed to start N times in Ns — circuit-breaker open" (`src/lsp/manager.rs`).
- Cause: the Kotlin LSP circuit-breaker trips when two codescout instances target the same Kotlin project concurrently (still reproducible: unverified). The server is `kotlin-lsp` (`src/lsp/servers/mod.rs`).
- Workaround: use `grep`.
- See `docs/issues/archive/2026-04-24-find-symbol-kotlin-multi-session.md` (lock contention, 8 s per-language budget) and `docs/issues/archive/2026-05-30-cross-worktree-kotlin-jvm-shared-system-path.md` (per-instance system-path fix). The circuit-breaker landed in `dc44ac3d`.

## Reaffirmed

2026-12-21: Checked both archive bug files (changed only by 12294791e identity cutover link rewrites) and src/lsp/manager.rs (circuit-breaker error message still present).
