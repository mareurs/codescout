---
kind: entry
status: open
title: LspClient Socket transport amplifies did_open N times and stays in 5-min cold start
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:anonymous'
status_since: 2026-12-04
---

**What happened or what I chose:** Read-only audit of `src/lsp/client.rs` (HEAD `19643905b`) found two live Socket/Mux bottlenecks explaining why `overview_uses` and `references` stall against `rust-analyzer` / `kotlin-lsp`:
1. On `LspTransport::Socket`, `LspClient::did_open` (`src/lsp/client.rs:1498-1545`) skips client-side `open_files` dedup so the mux can dedup — causing `LspClient::references` (`:1725`) inside `overview_uses` to read from disk, canonicalize, JSON-serialize, and send the entire file on every symbol (`48 x 951 KB ≈ 45.6 MB` IPC for `src/server.rs`).
2. `LspClient::connect*` (`:987, 1002-1006`) never sets `init_completed_at`, keeping every new MCP client connected to an already-warm mux inside `COLD_START_WINDOW` (`5` min) with a `5s` `request_until_answered` retry budget (`:1549-1594`) instead of `1s`.

**Why it matters later:** Deduplicating `did_open` client-side per `(path, disk_signature)` on `Socket` transport and setting `init_completed_at` on mux attach are `$0` fixes that immediately cut IPC bloat and spurious 200ms retries. (Addresses the unexplained server-vs-direct gap noted in `2026-11-30-one-call-for-a-whole-file-question-symbols-that-carry-each`.)
