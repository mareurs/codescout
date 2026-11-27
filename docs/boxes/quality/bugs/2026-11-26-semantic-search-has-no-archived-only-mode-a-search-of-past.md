---
kind: entry
status: fixed
title: 'semantic_search has no archived-only mode: a search of past work cannot exclude live code'
closed: 2026-11-27
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:severity codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-27 open -> landed codescout:anonymous'
- '2026-11-27 landed -> fixed codescout:anonymous'
severity: medium
status_since: 2026-11-27
---

**What happens:** `semantic_search` takes `include_archived: bool` (default false). The default hides chunks of archived documents; `true` returns live and archived chunks mixed. No value returns only archived chunks, so a search of past work (closed trackers, old plans, `docs/issues/archive/`) cannot leave live code out of the results.

**Where:** `src/tools/semantic/semantic_search.rs` (the `include_archived` schema entry and `apply_archived_note`) and `src/retrieval/search.rs` `RetrievalClient::search_in`. No anchor: the first file has uncommitted changes from another session.

**Why it matters:** The user requested a three-valued archive filter. The original ADR [[2026-11-26-semantic-search-hides-archived-chunks-at-query-time-by-a]] deferred the archive-only mode.

**Fix:** `archived` accepts `exclude`, `only`, and `include`. `only` searches Markdown under `archive/` even in code mode. `include` allows archived hits in full mode, and an older `include_archived=true` call selects it when `archived` is omitted. The shared retrieval path applies the filter before pagination and widens the window within the existing refetch limit. A short page signals truncation when potentially eligible hits lie beyond that bound.

**Check:** The wiring tests exercise all three modes and the legacy alias. Tests also cover an archived hit reached by widening the window, and a bounded window dominated by live hits.

**Unverified:** the refetch cost of `only` on a repository whose archive is a small share of the chunks.

## Fix provenance

- **SHA:** `f7236d96506a6656cc9eb0a781c43782125ab599` (`experiments`)
- **patch-id:** `be5a024f4a149fb54f78be107943bf9861e8e3ab`

## Closed

The integration gate passed formatting, Clippy, 14,412 lean Rust tests, 14,512 default Rust tests, doc tests, and 2,825 Python tests. The later rebase changed documentation only. The 44 selected documentation, packaging, and resource tests passed on the updated checkout.
