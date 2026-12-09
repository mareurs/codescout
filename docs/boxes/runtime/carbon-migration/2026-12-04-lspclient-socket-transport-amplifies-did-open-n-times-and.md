---
kind: entry
status: done
title: LspClient Socket transport resends the whole file on every did_open; the socket cold-start window is by design
closed: 2026-12-07
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-04 edited:title codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-07
---

**What happened or what I chose:** Read-only audit of `src/lsp/client.rs` (HEAD `19643905b`) found two live Socket/Mux bottlenecks explaining why `overview_uses` and `references` stall against `rust-analyzer` / `kotlin-lsp`:
1. On `LspTransport::Socket`, `LspClient::did_open` (`src/lsp/client.rs:1498-1545`) skips client-side `open_files` dedup so the mux can dedup — causing `LspClient::references` (`:1725`) inside `overview_uses` to read from disk, canonicalize, JSON-serialize, and send the entire file on every symbol (`48 x 951 KB ≈ 45.6 MB` IPC for `src/server.rs`).
2. `LspClient::connect*` (`:987, 1002-1006`) never sets `init_completed_at`, keeping every new MCP client connected to an already-warm mux inside `COLD_START_WINDOW` (`5` min) with a `5s` `request_until_answered` retry budget (`:1549-1594`) instead of `1s`.

**Validation 2026-12-04 (second session, checked against the code):**
- Part 2 is not a bug. The doc comment of `LspClient::in_cold_start_window` (`src/lsp/client.rs:995-1001`) keeps socket clients, which never run `initialize`, in the patient window on purpose: a new client cannot know whether the mux's server is warm. Setting `init_completed_at` on attach gives a 1 s budget against a cold server, and a cold server answers `null` or `[]`, so the client returns false empty answers. A fix that keeps the intent: the mux tells the client when its server finished `initialize`, and the client anchors its window there.
- Part 1 is real but not measured. The mux drops a duplicate `didOpen` (`src/lsp/mux/process.rs:576-583`, `DocumentState::open`), so the language server does not process the file again. The waste is the client's disk read and JSON encoding, the socket transfer and the mux's decoding. `48 x 951 KB` is a calculation, not a measurement, and no measurement ties it to the stalls. A client-side dedup must clear its open-file set when the mux connection is made again.

**Why it matters later:** Measure the `did_open` cost of one `symbols` call on `src/server.rs` before the fix. Do not move the cold-start anchor unless the mux reports its server's state.

**Progress 2026-12-05:**
- **Part 2 resolved properly:** `src/lsp/mux/process.rs` now records `init_completed_at` on `MuxState` and sends `init_age_ms` in the connect `init` message; `src/lsp/client.rs` anchors `LspClient::in_cold_start_window` to `mux_init_age + started_at.elapsed()` when present (falling back conservatively to `started_at` for legacy/test peers that omit `init_age_ms`). This eliminates all `11 / 11` wasted `45 s` `references` settle waits on warm muxes and avoids `3 s * N` cold retry sleeps on `-32801` while keeping full cold-server protection when a mux is genuinely cold.
- **Part 1 measured:** A single `didOpen` of `src/server.rs` (`951 KB`) over the live rust-analyzer Unix socket took `6.0 ms` in a Python probe (implying `~290 ms` across 48 symbols in `overview_uses`, negligible compared to the `23.5–45 s` `references` tail). Leaving Part 1 open at low priority.

## Closed

Part 2 resolved (mux side b0f513d20; client side in 5cf5094b9). Part 1 measured on 2026-12-05: one didOpen of src/server.rs (951 KB) over the live socket took 6.0 ms, about 290 ms across 48 symbols, negligible against the 23.5-45 s references tail. No fix is worth its code; closed by the 2026-12-07 review.
