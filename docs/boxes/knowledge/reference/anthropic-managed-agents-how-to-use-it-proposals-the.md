---
kind: entry
status: in-force
title: 'Anthropic "Managed Agents": How to use it (proposals; the operator decides)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

1. **Keep codescout passive.** Do not build a harness or a brain. Offer hands and a durable store. This also fits the operator's positioning of 2026-11-15 (own skills, one thin Claude Code adapter).
2. **Test every new feature against the split:** does the server guarantee durability and querying only, with shaping left to the consumer? The hot view passes. A feature that decides what the model sees (for example an auto-injected summary written by a generative step) fails, and belongs in a hook.
3. **No cursor on catalog writes.** The cursor plan for `audit_log` (`docs/superpowers/plans/2026-11-15-audit-log-resume-cursor.md`) is archived: E8-3 deleted `audit_log` (2026-12-04). A forward read over the session log would need a new store.
4. **Make state cattle.** Keep a durable copy of working state outside any worktree: the SDD ledger is the case that failed to qualify on 2026-11-15.
5. **Date our own harness compensations.** Rules that exist because of a model weakness (review escalation to Opus, "do not poll", compaction hand-offs) should carry a `revisit_by`, using the lifecycle collections, so that they are re-judged when the model changes. This is the article's "assumptions expire" principle applied to our CLAUDE.md rules. Idea only: no entry exists yet.
6. **Do not copy the service's credential patterns without a threat model.** If codescout ever proxies credentials, run `buddy:security-ibex` first.

**Part of:** [[anthropic-managed-agents-brain-hands-session-reference-for]]
