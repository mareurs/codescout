---
kind: entry
status: accepted
title: 'Box v2 partition: a core set of entry types is named once, apart from the places that hold them'
anchors:
- src/librarian/lifecycle/types.rs#TYPE_KEYS sha256:c21f04ef56d5b187b61e976ff45b7ef5da49e9ba85281785f94e38639ce7405b
- src/librarian/lifecycle/types.rs#CORE_FILES sha256:fcec27855499a8d02cd50cf6d955a0b417a1d1d6567c4ee0dfdd20fac561fc87
- src/librarian/lifecycle/types.rs#expand_types sha256:7b84644e71cfaa22d3bd05a2705b3f49ac3f6fed36be6c5bc9636b68c1476e76
confidence: med
created: 2026-12-08
entry_kind: decision
log:
- '2026-12-08 accepted created codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
- '2026-12-20 accepted confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 accepted confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-24 accepted confirmed codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
status_since: 2026-12-24
---

**What happened or what I chose:** Accepted by the operator on 2026-12-08 (option C of three). A box entry type (schema, statuses and their lifecycle, natural verbs, body sections) is defined once and named by collections; it is no longer copied into each collection readme.
- A small core set of types ships with codescout (candidates: bug, decision, law, inbox, log, question), each with its natural verbs, the same in every repository.
- A repository may extend a core type in one place (e.g. report-poc's `bug` with a `lane` field). An extension may only add fields, body sections and verbs; it cannot change the core lifecycle.
- A collection is a place: a name, an area or scope, and the type it holds. Making a box becomes one line.

**Refinement 2026-12-08 (operator: "e perfect"), after a read of `CollectionSchema` (`src/librarian/lifecycle/schema.rs:192-249`):** two collection roles. A **typed ledger** holds one type; its lifecycle and verbs come from the type. A **staging** collection (sprint, scratch, inbox, session logs) holds drafts of any type under one capture-and-route lifecycle and ends each draft by routing it to the ledger of its type. Default retrieval reads ledgers only. The type resolves into `CollectionSchema` at load, so the first step changes no consumer; consumers then move from the `DECISION_KIND` literal (imported in 6 modules) to type traits. `CollectionSchema` today mixes type fields (`statuses`, `fields`, `anchored_kinds`, `judged_kinds`, `memory_kinds`, `files` by kind) with place fields (`lifetime`, `owner`, `commit`, `hot_cap`, `ranking`, `entry_tags`).

**Context:** evidence in [[2026-12-08-box-v2-evidence-what-agents-did-with-boxes-in-the-last-3]]: `inbox` rebuilt by copy in 4 readmes, undeclared `Lane:` on 48 report-poc bugs, guessed verbs (32 `lessons` errors), enum drift (`medium` vs `med`).

**Alternatives considered:**
- A, core types only: rejected; every local need waits for a codescout change.
- B, per-repository types only: rejected; verbs differ by repository, which is the cause of the guessed-verb errors.

**Consequences:** Easier: one-line box creation, guessable verbs, no drift by copy. Harder: two levels of definition (IRON LAW 1), so the extension rule above must hold; existing readmes need a migration.

**Change scenario absorbed:** a lifecycle fix to `bug` (e.g. a renamed severity value) lands once and reaches every repository without editing readmes.

**Revisit when:** the design doc shows that an extension needs to change a core lifecycle, or the core set grows past about 8 types.

**Confidence:** medium. The core set and the verbs are not designed yet.

**Scope:** Covers the partition of type and place. It does not cover retrieval, hook delivery or the migration path.

**Anchored in part (2026-12-17):** Box v2 phase 1 shipped the core types `bug`, `task`, `decision` and `law` and type-named collection readmes (commits `22f27c73c`, `ea1254537`); phases 2-5 stay open in `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md`. This entry overrides, by operator choice (2026-12-08, session `97821387`, translated: "I would like to do Box v2 anyway"), the gate of [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]] only for the partition of type and place. The other ideas of that residual (composite box templates, box-level checks, `freeze`, `derived.db` projections) keep its gate.

## Amendments

2026-12-21: `memory` is added as the 5th core type (`bug`, `decision`, `law`, `memory`, `task` — within the `Revisit when: core set grows past about 8 types` bound) per [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]. The `#CORE_FILES` anchor in `src/librarian/lifecycle/types.rs` was refreshed on 2026-12-21 (`TYPE_KEYS` and `expand_types` remain unchanged).

## Reaffirmed

2026-12-20: Added code anchors for the implemented core types table and expansion helpers.

2026-12-21: added memory as the 5th core type in CORE_FILES (see 2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen).

2026-12-24: Knowledge Graph Slices 1-4 preserved the single-source TYPE_KEYS and expand_types partition in src/librarian/lifecycle/types.rs while adding relation shapes and judged metadata. The decision holds; anchors re-hashed.
