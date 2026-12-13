---
kind: entry
status: in-force
title: 'Anthropic "Managed Agents": Where it does not match (gaps, not recommendations)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- **No per-actor read of catalog writes exists since E8-3 (2026-12-04); the rest of this item describes the code of 2026-11-15.** Then: the per-actor read existed; the resumable forward read did not. CORRECTION (2026-11-15, same day, after a closer read): the first draft of this note said no read of the logs existed. That was wrong. `librarian(action="audit_log")` (`src/librarian/tools/audit_log.rs`) queries `catalog_audit` by `tbl`, `row_id`, `actor`, `op`, `since`, `until` (epoch ms), newest first, `limit` default 50 and at most 500, with `truncated`, `filtered_total` and a `scope` block, and it merges other hosts' committed shards. `actor` is `codescout:<session-id>` (`resolve_actor`, `src/librarian/catalog/audit/mod.rs`), so "what did session X write" is already answerable. `codescout call doc '{"action":"event_list",…}'` reads one artifact's events (`since`/`until`/`kinds`/`limit`, `truncated`). The first grep missed both because I searched for a tool action named `events`. What is missing: a cursor. `audit_log` has no `after_seq`, no ascending order and no next-cursor, although `catalog_audit.seq` is `INTEGER PRIMARY KEY AUTOINCREMENT` (strictly increasing and never reused after a prune). Events are audited too (`AUDITED_TABLES` has `events`), so one cursor covers both logs. The log records catalog writes only, not an agent's reads or tool calls.
- **No `wake(sessionId)`.** A session resumes from trackers, memories and the hot view, all hand-written. Compaction in this session was exactly the irreversible choice the article describes. What survived was what we had already written to memory and trackers.
- **Pets exist in our own process.** Example from 2026-11-15: the git-ignored SDD workspace (ledger, briefs, reports, review packages) lives inside the worktree and dies with it. We kept only a summary in `collection-hot-view-state`. That workspace is a pet in the article's sense.
- **Credential isolation is not assessed here.** I did not check `run_command` against the article's "tokens never reachable from the sandbox" rule. Treat it as an open question, not a finding.

**Part of:** [[anthropic-managed-agents-brain-hands-session-reference-for]]
