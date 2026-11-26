---
kind: entry
status: open
title: 'semantic_search has no archived-only mode: a search of past work cannot exclude live code'
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:severity codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
severity: medium
status_since: 2026-11-26
---

**What happens:** `semantic_search` takes `include_archived: bool` (default false). The default hides chunks of archived documents; `true` returns live and archived chunks mixed. No value returns only archived chunks, so a search of past work (closed trackers, old plans, `docs/issues/archive/`) cannot leave live code out of the results.

**Where:** `src/tools/semantic/semantic_search.rs` (the `include_archived` schema entry and `apply_archived_note`) and `src/retrieval/search.rs` `RetrievalClient::search_in`. No anchor: the first file has uncommitted changes from another session.

**Why it matters:** the user asked for a three-valued filter: exclude (default), only, mixed. The ADR `2026-11-26-semantic-search-hides-archived-chunks-at-query-time-by-a` ships exclude and mixed and says "The `archived=only` mode is not built." and lists "an `only` mode" under Revisit-when.

**Fix:** replace the boolean with one parameter `archived` with values `exclude` (default), `only`, `include`. Keep `include_archived=true` as an alias of `include` for existing callers. `RetrievalClient::search_in` keeps only the chunks where `is_archived_path` is true when the value is `only`. The refetch loop (`ARCHIVED_REFETCH_ROUNDS`) must cover the opposite case: with `only`, live chunks dominate the top, so the page may need more rounds. Decide whether `doc find` also takes `archived: only`; the two must mean the same thing.

**Check:** a test with a query that matches one live file and one `archive/` file returns only the archive file under `only`, only the live file under `exclude`, both under `include`. The response names the mode.

**Unverified:** the refetch cost of `only` on a repository whose archive is a small share of the chunks.
