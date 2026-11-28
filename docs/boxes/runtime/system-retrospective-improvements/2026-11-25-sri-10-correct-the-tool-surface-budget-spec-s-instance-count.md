---
kind: entry
status: done
title: 'SRI-10: Correct the tool-surface-budget spec''s instance count'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-10
**Notes:** DONE 2026-09-01. Spec's Rejected + Revisit-when corrected: graft recorded as confirmed 2; query/title_contains/preview retired as wrong class ([[ic-15-accepted-parameter-silently-dropped:IC-15]], [[codex-pilot-checks-2026-10-13:T-2]]'s). Net 2 confirmed 1 live, trigger NOT fired. [[codex-pilot-checks-2026-10-13:T-9]]'s guard now detects instance 3 automatically
**Status:** done
**Task:** Correct the tool-surface-budget spec's rule-of-three instance count ([[2026-08-18-tool-surface-budget-design]])

## SRI-10 — Correct the tool-surface-budget spec's instance count

**Why:** `0e0316e9036d7f16` § *Rejected* defers `schemars` derivation under a `tool-registration-rule-of-three` resting on *"one confirmed instance (F-1) plus one unverified (`query` / `title_contains` / `preview` passed by agents, unadvertised — origin not yet checked)"*. Both halves are now checkable, and the count moves in **both directions**:

- `graft` is a **new confirmed** instance ([[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]]) — the count rises to 2 confirmed.
- The unverified one is **the wrong class** and should be retired. Verified 2026-09-01: no `Args` struct under `src/librarian/tools/` accepts `query`, `title_contains` or `preview` (sole grep hit is an unrelated fn parameter, `get.rs:35`), and `find::Args` cannot carry `deny_unknown_fields` because the dispatcher passes sibling actions' keys through. So those three are neither advertised **nor** accepted — agents guessed the names and serde dropped them silently. That is [[ic-15-accepted-parameter-silently-dropped:IC-15]] accepted-parameter-silently-dropped, i.e. **[[2026-11-25-sri-2-unknown-field-rejection-as-a-workspace-wide-invariant:SRI-2]]'s** class, not this one.

**Net: 2 confirmed, 1 live. The trigger has NOT fired.** Recording this is what keeps the gate honest — an inflated count fires the rewrite early exactly as a stale one never fires it at all.

**Shape:** update § *Rejected* and § *Revisit-when* through the catalog. Re-point the retired instance at [[2026-11-25-sri-2-unknown-field-rejection-as-a-workspace-wide-invariant:SRI-2]].

**Acceptance:** the spec names its instances with their verification status, and a reader can tell how far the trigger is from firing without re-deriving it.
