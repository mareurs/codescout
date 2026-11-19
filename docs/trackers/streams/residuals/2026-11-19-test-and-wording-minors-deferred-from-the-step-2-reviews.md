---
kind: entry
status: open
title: Test and wording minors deferred from the step-2 reviews (nine doc actions)
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md
status_since: 2026-11-19
---

Minors the reviewers raised and the fix wave did not take (all are cosmetic or test-strength; none changes behaviour):

- `src/librarian/advertised.rs`: a stray blank line near line 320.
- `src/server.rs` test `a_hidden_action_still_reaches_its_arm_over_the_server_call_path`: `probe_required("graph")` omits `depth`, so the `graph` arm is reached without the hidden parameter.
- `src/librarian/tools/artifact.rs` around lines 1356, 1454 and 1866: test comments still say "advertised" where they mean "callable".
- A local variable named `advertised` in a test, and a private `advertised_actions` in `src/librarian/tools/librarian.rs` that is a misnomer for the `librarian` tool (not the `doc` rename).
- The `unwrap_or("")` in the test helper that reads an action name.
- The budget-log phrase "new parameters on other tools need it" in `src/server.rs`.
- The scripting guide says the nine actions "work too" (`src/prompts/guides/scripting.md`); the byte cap is 2000, so any reword must stay under it.

**What closes it:** one small cleanup commit; none needs its own plan.
