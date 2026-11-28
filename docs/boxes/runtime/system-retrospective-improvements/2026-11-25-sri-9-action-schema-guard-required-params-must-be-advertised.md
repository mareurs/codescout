---
kind: entry
status: done
title: 'SRI-9: Action→schema guard: required params must be advertised'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-9
**Notes:** DONE 2026-09-01. param_probe::assert_required_are_advertised, wired at all 4 probe sites. Born red on graft (earned break, not staged). Reuses Spec::required rather than adding a third list
**Status:** done
**Task:** Action->schema guard: every required Args field of every action appears in the advertised schema

## SRI-9 — Action→schema guard: required params must be advertised

**Why:** `every_action_labelled_schema_key_is_honored_by_that_action` (`src/librarian/tools/artifact.rs:350`) iterates `schema["properties"]` — it checks **schema→action** only. Nothing checks the reverse, which is why [[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]]'s defect survived. Sharper: that test's own `required()` helper **hardcodes** `from_id`/`into_id` for `graft` (`artifact.rs:386-389`), so the knowledge that would have caught the bug was written down, out-of-band, inside the test that missed it — § *Two-representations-one-truth* ([[2026-11-25-sri-6-two-representations-one-truth-seams:SRI-6]]) occurring inside the guard.

**Shape:** assert the reverse direction — every required (non-`Option`, no `serde(default)`) field of each action's `Args` appears in `schema["properties"]`. Derive one list from the other rather than maintaining a second hand-written table.

**This is worth MORE because the structural fix is deferred.** `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md` gates `schemars`-derived schemas on a third instance of *advertised ≠ accepted*. Until that fires, this guard is what **detects** instance 3 rather than waiting for someone to trip over it — CLAUDE.md § *Observer Blindness*'s "check that runs when nobody is worried".

**Acceptance:** written **before** [[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]] so it goes red on `graft` naturally — that is the deliberate break, earned rather than staged. Then green after [[2026-11-25-sri-8-advertise-graft-s-required-params:SRI-8]], with a param deletion re-reddening it.
