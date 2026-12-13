---
kind: entry
status: done
title: 'bug-fix: unknown-key note needs an escape list; two honoured keys are undeclared'
closed: 2026-12-13
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:b3c513d3-1ef7-422e-b23c-a9365a090d3f'
- '2026-12-13 open -> done codescout:b3c513d3-1ef7-422e-b23c-a9365a090d3f'
status_since: 2026-12-13
---

**What happened:** the bug entry's Fix says to compare the top-level keys with `input_schema()["properties"]` and note each unknown one. A read-only scan of the source that serves each tool (script in the session scratchpad) found keys that are read but not declared: `search_by_description` reads `include_archived` (src/tools/semantic/semantic_search.rs `resolve_archive_mode`) and `mode` (same file, `include_docs`). A plain schema comparison would say "not applied" about two keys that are applied. `librarian` also already reports undeclared keys itself (`ignored_params`, src/librarian/tools/librarian.rs `undeclared_keys`), so a generic note would repeat it.

**What I did:** scope the fix to a per-tool escape list (`Tool` hook, default empty) and let `librarian` keep its own report.

**Worth keeping:** before a generic "unknown key" check, scan each tool's source for keys it reads but its schema does not declare. `schema_reads_tests.rs` checks only the other direction (declared keys that are never read).

## Closed

Applied in c967ee440: Tool::accepted_undeclared_params, with the two search_by_description keys listed and a test that fails on a stale entry.
