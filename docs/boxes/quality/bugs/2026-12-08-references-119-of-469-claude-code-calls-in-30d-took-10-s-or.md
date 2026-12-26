---
kind: entry
status: fixed
title: 'references: 119 of 469 claude-code calls in 30d took 10 s or more'
closed: 2026-12-26
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
- '2026-12-17 open -> landed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:unverified codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-26 edited:unverified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-26 landed -> fixed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-26
unverified: 'RESOLVED 2026-12-26: closed for the settle-wait cause; the tail moved to 2026-12-26-references-13-of-98-claude-code-calls-take-10-to-38-s-on'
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

**Progress 2026-12-07 (review, checked in git and the code):** Both fixes are in HEAD and in the installed binary (built 2026-12-07 11:58).
- Fix (1): the mux half (`init_age_ms` in the connect `init` message) is `b0f513d20`. The client half (`LspClient::mux_init_age`, the anchored `in_cold_start_window` and its three tests) landed earlier, inside `5cf5094b9`, the `symbol_model` refactor, through the shared index.
- Fix (2): `CALL_HIERARCHY_BOUND.min(budget_left)` for every cross-check (`src/tools/symbol/references.rs`, `let bound = ...`) and its tests (q) and (q2) in `references_settle_tests.rs` also landed inside `5cf5094b9`. A revert of `5cf5094b9` would remove both fixes with the module move.
- Not measured yet: `usage.db` holds only 6 `references` calls since 2026-12-06, too few to compare with the `119 / 469` baseline.
- Not addressed by either fix: the concurrent bursts (`47`, `39.5%`) and the server time of `textDocument/references` itself on common identifiers.

**Measured 2026-12-17** (`.codescout/usage.db`, `tool_name=references`, `client_name=claude-code`, `latency_ms >= 10000`; the installed binary since 2026-12-07 12:00 holds both fixes): 11 of 82 calls (13.4%), against 110 of 412 (26.7%) for 2026-11-05 to 2026-12-05. Exhausted settle waits (about 45 s): 11 before, 0 after, so fix (1) shows its effect. `LSP request timed out after 30s`: 13 before, 1 after (2026-12-14, `MemoryStore/write`). The 11 slow calls left take 13 to 38 s: 9 isolated successes on common identifiers and two pairs inside the same minute (2026-12-10 20:59, 2026-12-15 08:01), the two causes the fixes do not address. Not established: that fix (2), the 5 s bound on the call-hierarchy cross-check, did anything of its own (no per-phase timing in `usage.db`), and whether 82 calls in 10 days is enough to call 13.4% a rate (a count of 11 moves it by 3 points per 3 calls).

**Close when:** a 30-day window after 2026-12-06 with at least about 100 `claude-code` calls shows the share of calls `>= 10 s`; or the Stage 4b verdict drops code-intel. Use of `references` fell to 1-5 calls a day, so this item has low weight until that verdict.

## Fix provenance

- **SHA:** `b0f513d2016dfc94d9e80edf607e37650466ecec` (`experiments`)
- **patch-id:** `3da124b4c03ef1f33bc1b665bede9f7170147b87`
- **SHA:** `5cf5094b9b51efd629062e66d8fc0d470b063af0` (`experiments`)
- **patch-id:** `830535d1f50c87a5c87a7792fc7ae3fdf4c0a31a`

## Closed

Fixed for the settle-wait cause. `.codescout/usage.db`, claude-code, 2026-12-07 to 2026-12-20: 0 of 98 calls used up the 45 s settle wait (11 of 469 before), and 13 of 98 took 10 s or more (119 of 469 before). Both fixes and their tests are in HEAD. The sample is 98 calls in 14 days, not the 30-day window that the entry asked for; no call came after 2026-12-20. The slow calls that are left are [[2026-12-26-references-13-of-98-claude-code-calls-take-10-to-38-s-on]].
