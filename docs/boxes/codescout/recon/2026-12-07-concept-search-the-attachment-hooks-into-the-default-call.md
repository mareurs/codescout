---
kind: entry
status: done
title: 'concept-search: the attachment hooks into the default call_content, not an override'
closed: 2026-12-24
created: 2026-12-07
entry_kind: win
log:
- '2026-12-07 open created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec 2026-12-07-concept-grep-search-design said the attachment overrides `call_content` on `Grep` and `RunCommand` and cuts a shared search function out of `semantic_search.rs`. The scout read `Tool::call_content` (src/tools/core/types.rs:1550): its default is several hundred lines (param aliases, write guards, path stripping, post-phase fan-out, buffering). An override would copy it or list itself in `POST_PHASE_BYPASSES`. The default already runs async lookups after the call and before `run_post` (`doc_drift`, `doc_unanchored`), which is the slot the attachment needs.

**What I did:** the plan adds one trait method with a default of `None` (`concept_event`) and one async step in the default `call_content` beside `doc_drift`. The search runs as `SemanticSearch.call(json!({...}), ctx)` in-process, which reuses the worktree, archive and error handling without a cut. The concept row joins the four existing task-local sinks in `UsageRecorder::record_content` and is written next to `job_ends::row_written` with `conn.last_insert_rowid()`.

**Worth keeping:** before a plan overrides a trait method, read the default body; a hook in the default is often one slot away.

## Closed

The work it describes has ended. Hook landed. (src/tools/core/types.rs:1647 concept_event)
