---
kind: entry
status: fixed
title: A symbols name search under a directory path asks documentSymbol for every file with no name prefilter, so path=src is slower than no path
anchors:
- src/tools/symbol/symbols.rs sha256:e4864055242a892cf110e6c7af2d326ce1a682b7200e0b94b9c6c0c8a62ff8a5
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> landed codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 landed confirmed codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:unverified codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 landed -> fixed codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
severity: med
status_since: 2026-12-13
unverified: The prefilter assumes a language server names a symbol with text that holds the last identifier segment of the pattern; checked by reasoning (rust-analyzer impl names), not server by server.
---

**Summary:** `symbols(name=X, path=<directory>)` goes through `search_files_restricted` (`src/tools/symbol/symbols.rs:602-737`). It walks the directory and sends `textDocument/documentSymbol` for every source file, one after the other, with no test on the file's text. The project-wide branch (`search_project_symbols`) skips every file whose text lacks the name (`name_prefilter_needle`, `:1087`, from the fix of [[95e240ad522e54b8]]). So an agent that narrows a search to a large directory gets a slower answer than one that does not narrow it.

**Symptom:** live, 2026-12-13, this checkout (629 `.rs` files under `src`; 2 hold `relevance_rank`), one call after the other: `symbols(name="relevance_rank", path="src")` 5629 ms; `symbols(name="relevance_rank")` 1212 ms; same single match. In usage.db (client `claude-code`, 30 days to 2026-12-13 12:22 UTC), name searches without a body under a directory: 58 calls from 39 sessions, p50 5606 ms, p90 19312 ms, 24.1% at 10 s or more; `path="src"` alone is 33 of them, p50 8814 ms. Name searches on a file path: p50 24-36 ms.

**Reproduction:** HEAD `e24dbda9b`. Call the two searches above in that order and read `latency_ms` of the last two `symbols` rows of `.codescout/usage.db`.

**Root cause:** the directory branch builds its file list from the walk (`:624-634`) and calls `client.document_symbols(file_path, …)` (`:708`) for each file before any name test. The cost grows with the number of files, not with the number of matches; the 20 s `DEFAULT_RESTRICTED_SEARCH_BUDGET_MS` (`:69`) is what bounds it.

**Fix:** apply the project branch's prefilter in the directory and glob walk: read the file, skip it when `name_prefilter_needle(pattern)` is `Some(n)` and the lowercased text lacks `n`, and only then ask the server. To check before the fix: the prefilter's safety argument (`:1079-1086`) is written for tree-sitter names, which come from the text; a language server's names (rust-analyzer's `impl Trait for Type`) must also hold the last identifier segment of the pattern in the text, which the prefilter's identifier-only rule seems to cover but nobody has verified for each server.

**Evidence:** found while asking why `symbols` name searches without a body looked slower than with one (CAP-19 open question 3 in `docs/trackers/capability-proposals.md`). That difference is a mix effect: on a file path the two modes are equal (p90 362 ms and 366 ms), and 33% of the no-body calls go to a directory or no path against 12% of the body calls.

**Verified live (2026-12-13 13:47 UTC, release of 373adb062, after `/mcp`):** after one warm-up pair, `symbols(name, path="src")` took 167 ms (`leg_key`), 167 ms (`relevance_rank`) and 114 ms (`dedup_key`), against 5629 ms for `relevance_rank` before the fix; the same names with no path took 3065, 3158 and 845 ms. A directory search is now faster than a project-wide one, as narrowing should be. The no-path time is the `workspace/symbol` leg of [[2026-12-13-the-8-s-workspace-symbol-budget-fix-of-95e240ad522e54b8]].

**Tests added:** in
 `src/tools/symbol/tests.rs`: `a_directory_search_asks_the_server_only_for_files_whose_text_holds_the_name` (RED 3 calls, GREEN 1), `a_directory_search_for_a_pattern_with_spaces_asks_every_file` (a guard: green before and after), `a_cut_notice_counts_a_file_ruled_out_by_its_text_as_searched` (a mutation of the count fails it). Three budget tests wrote files without the searched name; their files now hold it, their assertions unchanged.

**Resume:** TDD: a test that a directory search with an identifier-shaped name asks the server only for files whose text holds the name (a counting mock LSP), then the prefilter; re-run the pair above.

## Fix provenance

- **SHA:** `373adb06265e2ca4a417b6ff7a58a278aa5517a9` (`experiments`)
- **patch-id:** `974a6642a9283d338587cfc04e1563c123fef6f7`

## Closed

Cause removed in 373adb062 (the directory branch rules a file out by its text before it asks the server), three regression tests, and verified live after a release: path="src" 114-167 ms against 5629 ms.
