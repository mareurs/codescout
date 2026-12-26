---
kind: entry
status: promoted
title: 'Box v2 partition: entry types are named once (a small core set shipped with codescout plus local extensions), apart from the place that holds them'
closed: 2026-12-08
created: 2026-12-08
entry_kind: decision
log:
- '2026-12-08 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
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

**Unanchored:** a design direction; no code implements it yet. It overrides, by operator choice, the gate of [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]] (Box v2 after the evals).

## Closed

**Promoted to:** knowledge/adr, entry 2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once.
