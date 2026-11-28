---
kind: entry
status: done
title: 'SRI-11: Fix the bare missing-param error, then cut the prose compensating for it'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-11
**Notes:** RESCOPED then DONE 2026-09-01. Premise was stale: 'missing field patch' was already fixed at 60df0d76 (2026-08-27 18:46) and my 29-day count straddled the fix - 11 occurrences, ALL before it, 0 after. Live population re-derived post-fix: 9 of 15 are bare serde messages from the remaining bare `?` sites. Fixed augment.rs + state_at.rs; workspace_state_at/context/find/reindex have no required params so their bare `?` cannot fire. Prose cut dropped - the paragraph it would remove documents a defect that no longer exists in that form, so no [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] needed
**Status:** done
**Task:** Make artifact(update)'s missing-patch error name its action, then cut the prose compensating for it

## SRI-11 — Fix the bare missing-param error, then cut the prose compensating for it

**Why:** `missing_required_param` is the **#2 error family** across the librarian tools (41, behind `edit_stale_match` at 44). **12 of the 41 are `missing field 'patch'`** — the raw serde message from `artifact(action="update")`. Its siblings (`get`, `graph`, `link`, `append_entry`, `update_entry`) already name the action and carry a hint; `update` does not. The `artifact` tool description *already documents this exact failure in prose* — so the per-request surface pays, on every request of every session, to describe a defect a one-line fix removes.

**Shape:** bring `update` (and any other bare-message action) up to the sibling pattern via `RecoverableError::with_hint`. **Then** cut the compensating paragraph from the description.

**Acceptance:** gate green; the cut is the **only** change in this cohort that removes prose the model reads, so it ships behind pre-registered `A-35` with an observational window on `err_family` (P-4, precedent [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]).
