---
kind: entry
status: fixed
title: 'lsp: a client started through the mux path logs lsp_language empty'
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> fixed codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
severity: low
status_since: 2026-12-13
---

**Seen:** live, 2026-12-13 20:09 UTC, after the release of 58c4803d8. The `lsp response` line of the rust `workspace/symbol` request reads `lsp_language=` (empty), while typescript, javascript, bash and python name their language.

**Cause (read, not yet fixed):** `with_language` is called once, in `src/lsp/manager.rs` (`do_start`, after `LspClient::start`). A client built by `connect_with_init_timeout` (the mux path) never gets the language, so its `language` stays `String::new()`.

**Effect:** only the log: the request span of a mux-served language cannot be told from the others, which is what 7e85cfc66 meant to fix. The `workspace/symbol leg` line still names the language, so the search timing is readable.

**Fix:** set the language where `get_or_start` builds the mux client, with a test that mirrors `an_lsp_response_log_line_names_the_client_s_language` on the mux path.

## Closed

Fixed in 6af3b2605: the one production site that returns a mux client now applies with_language. Test: a_client_reached_through_the_mux_names_its_language (RED left empty, right rust). Gate green. Not yet released.
