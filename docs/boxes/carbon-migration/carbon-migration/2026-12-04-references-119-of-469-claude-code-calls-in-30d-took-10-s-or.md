---
kind: entry
status: open
title: 'references: 119 of 469 claude-code calls in 30d took 10 s or more'
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-04
---

**What happened or what I chose:** The 2026-12-04 validation of the architecture review recomputed its `references` latency figure from `.codescout/usage.db` (30d to 2026-12-04, `latency_ms >= 10000`). The review gives `159 / 1,098` (`14.5%`), but that total mixes five clients: `claude-code` `119 / 469` (`25.4%`), `timing` benchmark `23 / 453`, no client name `12 / 161`, `probe` `3 / 13`, `codex-mcp-client` `2 / 2`. The benchmark rows hide the real-session rate.

**Cause breakdown verified 2026-12-05 (`.codescout/usage.db` + live warm mux probe against `src/tools/symbol/references.rs`):**
1. **Mutually exclusive split of all `119` slow `claude-code` calls (`>= 10 s`, all `.rs`):**
   - `47` (`39.5%`): concurrent bursts (`>= 4` overlapping `references` calls in the same session, dominated by `2026-12-01` parallel batches on `src/server.rs`).
   - `40` (`33.6%`): isolated slow successes (`10–44.9 s`), concentrated on common Rust identifiers (`record`, `rename`, `show`, `write_record`, `validate_entry`, `LibrarianRecoverableError`) and post-edit snapshots (`58.5%` of non-45s slow calls followed an edit within `30 s`, vs `25.3%` for `< 1 s` calls).
   - `13` (`10.9%`): `LSP request timed out after 30s: textDocument/references` (plus `1` offset-past-end error at `27.3 s`).
   - `11` (`9.2%`): exhausted `FIRST_CALL_SETTLE_WAIT` (`45.0 s`, `45,001..45,026 ms`) on file-local/private symbols (`fn show`, `fn fits`, `tool_skips_server_timeout`, `load_docs`, etc.). **All `11 / 11` ran against an already-warm mux** (`handshake_ms` `0..95 ms`, recent LSP calls within `10 min`), spinning because `src/lsp/mux/process.rs` does not report server init age, leaving `LspClient::in_cold_start_window` (`src/lsp/client.rs`) open for `5 min` on every new socket client. That same false cold-start window also amplifies `-32801 ContentModified` retry sleep from `300 ms * N` to `3,000 ms * N` (`src/lsp/client.rs:1037-1043`).
   - `7` (`5.9%`): small concurrent overlaps (`2–3` overlapping calls).
2. **Live warm-mux per-phase measurement (`7` real symbols on `codescout`'s warm `rust-analyzer`):**
   - On unique identifiers (`fill_absent_languages`, `show`, `existing_project_dir`, `write_record`, `tool_skips_server_timeout`): `didOpen` took `0.2–6.0 ms`, `documentSymbol` `2.9–73.1 ms`, `textDocument/references` `9.4–1,316 ms`, and `prepareCallHierarchy` + `incomingCalls` `1.9–61.2 ms`.
   - On common Rust identifiers: `src/usage/completeness_cause.rs:record` spent `27.5 s` in `textDocument/references` **plus `23.5 s` (`46.1%` of total wall time) in `callHierarchy/incomingCalls`**; `src/lsp/client.rs:rename` spent `24.2 s` in `textDocument/references` plus `3.75 s` in `incomingCalls`.
   - Yet in `src/tools/symbol/references.rs:859-864`, warm calls (`!waited`) give the best-effort call-hierarchy cross-check the entire remaining `tool_budget` (up to `55 s`) instead of `CALL_HIERARCHY_BOUND` (`5 s`), even though `call_sites_exceed_refs` fired `0 / 1,086` times across all five clients in 30d.

**Why it matters later:** Two zero-surface fixes directly address the preventable tail without regressing cold-server safety: (1) have `src/lsp/mux/process.rs` send `init_age_ms` in its connect `init` message so `LspClient::in_cold_start_window` reflects the mux server's real age (eliminating wasted `45 s` settle waits on warm muxes and `3 s * N` retry sleeps on `-32801`); (2) apply `CALL_HIERARCHY_BOUND.min(budget_left)` (`5 s`) unconditionally to the best-effort call-hierarchy cross-check in `src/tools/symbol/references.rs`, letting `InFlightRequest` cancel slow `incomingCalls` via `$/cancelRequest` while preserving full cross-check coverage on normal `< 100 ms` symbols.
