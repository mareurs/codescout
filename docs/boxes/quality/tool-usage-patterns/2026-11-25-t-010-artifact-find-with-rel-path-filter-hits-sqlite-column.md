---
kind: entry
status: recorded
title: 'T-010: `artifact(find)` with `rel_path` filter hits SQLite column-not-found'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-010
**Tool:** artifact
**Verdict:** wrong-tool
**Summary:** artifact(find) with filter {'rel_path': {'contains': 'tool-usage-patterns'}} — the example literally shown in the tool schema at artifact.rs:85 — failed at runtime with `no such column: rel_path`. Schema v6 dropped repo and rel_path as separate columns in favour of abs_path, but ALLOWED_FIELDS in filter.rs still listed both dead names, so the filter compiled to invalid SQL. Verdict line reads 'wrong-tool outcome — correct tool, broken field alias'. Fixed by remapping rel_path to abs_path in compile_leaf before SQL generation and removing phantom repo; regression tests rel_path_filter_compiles_to_abs_path_sql and repo_filter_rejected added in filter.rs.
**Prompt gap:** None needed — the tool description example was correct and now works; root cause was a schema-migration orphan in the filter allowlist, not a prompt issue.

### T-010 — `artifact(find)` with `rel_path` filter hits SQLite column-not-found
**Tool:** `artifact` (find)  
**Verdict:** wrong-tool outcome — correct tool, broken field alias.  
**What happened:** LLM passed `filter: {"rel_path": {"contains": "tool-usage-patterns"}}` (the example literally shown in the tool schema at `artifact.rs:85`). Got runtime error `no such column: rel_path`. Schema v6 dropped `repo` and `rel_path` as separate DB columns, consolidating to `abs_path` — but `ALLOWED_FIELDS` in `filter.rs` still listed both dead names, so the filter compiled to invalid SQL.  
**Fix:** Remapped `rel_path` → `abs_path` in `compile_leaf` before SQL generation; removed phantom `repo` from `ALLOWED_FIELDS`. Regression tests added: `rel_path_filter_compiles_to_abs_path_sql` + `repo_filter_rejected` (`filter.rs`).  
**Prompt gap:** None needed — the tool description example was correct and now works. Root cause was a schema-migration orphan in the filter allowlist, not a prompt issue.
