---
kind: entry
status: done
title: Test and wording minors deferred from the step-2 reviews (nine doc actions)
closed: 2026-11-20
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md
status_since: 2026-11-20
---

Minors the reviewers raised and the fix wave did not take (all are cosmetic or test-strength; none changes behaviour):

- `src/librarian/advertised.rs`: a stray blank line near line 320.
- `src/server.rs` test `a_hidden_action_still_reaches_its_arm_over_the_server_call_path`: `probe_required("graph")` omits `depth`, so the `graph` arm is reached without the hidden parameter.
- `src/librarian/tools/artifact.rs` around lines 1356, 1454 and 1866: test comments still say "advertised" where they mean "callable".
- A local variable named `advertised` in a test, and a private `advertised_actions` in `src/librarian/tools/librarian.rs` that is a misnomer for the `librarian` tool (not the `doc` rename).
- The `unwrap_or("")` in the test helper that reads an action name.
- The budget-log phrase "new parameters on other tools need it" in `src/server.rs`.
- The scripting guide says the nine actions "work too" (`src/prompts/guides/scripting.md`); the byte cap is 2000, so any reword must stay under it.

**Taken 2026-11-20** (landed `5cd170d18`..`ca2557bb3`): the local variable rename, the stale commit SHA in the budget log, and the ROADMAP line about the deleted file.

**Taken 2026-11-20, second wave** (landed `b137b16f5`; patch-id `0cef649da339710f12246b3b7c6fcf47880cc384` over `git diff fb9ee207b b137b16f5`, 4 files): the module doc of `advertised.rs` names nested removal and text edits; the blank line after `DOC_HIDDEN`; `names_param` reads the JSON-key form `"merge":` and has its own test (five forms it must see, five it must not); the redundant `use` in the type-error test is gone; that test asserts the exact message and not `||`; `librarian`'s private list is `callable_actions`; the budget-log phrase no longer claims what other tools need. Gate green on the rebased head: FMT, CLIPPY, LEAN (11848) and DEFAULT (11946) exit 0, 1976 Python tests passed.

**Left on purpose, each checked:**

- `probe_required("graph")` omits `depth`: not a defect. The test adds `depth` for `graph` itself, and its doc comment says so.
- The `unwrap_or("")` near `artifact.rs:947` only reads a hint that the failure message prints.
- The test names that contain "advertised" stay: recorded gate logs under `docs/trackers/ecc-integration/evidence/` cite them, and plan ruling R6 keeps them.
- The scripting guide says "work too": the file is 1999 of 2000 bytes, and the phrase is accurate for the door and `codescout py`.

**New finding from this wave:** `doc(get)` blames `id` for a wrongly typed parameter; filed as bug `05500cbbe1cf030a`.

**What closes it:** one small cleanup commit; none needs its own plan.
