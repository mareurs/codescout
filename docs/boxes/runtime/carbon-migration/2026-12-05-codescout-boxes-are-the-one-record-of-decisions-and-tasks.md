---
kind: entry
status: promoted
title: codescout boxes are the one record of decisions and tasks; consumer.db keeps only operational state
closed: 2026-12-08
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Proposed on 2026-12-05 after a read of the codescout-consumer boundary. The operator ruled on 2026-12-06 for this direction (R2, see "Revisit 2026-12-06" below); the external consumer side is not built yet.
- codescout boxes hold every decision and task of a repository. `consumer.db` (tables `decision`, `kv`, `summary`, deviations) holds only operational state: what the external consumer saw, when, and what it asked.
- The consumer's planned step 2, the "decision ledger" (`consumer/docs/boxes/consumer/design/2026-12-03-the-consumer-is-the-operator-s-attention-layer...`), becomes an index: each deviation row links to the codescout decision key it deviates from. It does not copy the decision text or keep its own lifecycle.

**Revision 2026-12-05 (reconnaissance, [[2026-12-05-codescout-consumer-boundary-the-decision-ledger-index]]):** The index described above already exists: `deviation.contradicts` (`consumer/src/db.ts:54`) holds a key from the watched repo's `box decisions --json`. The `decision` table of `consumer.db` is a queue of questions to the operator, so it is operational state, as this entry says. The real gap of step 2 is the writer: a "rule" closed as `write_now` becomes an entry of kind `note` in `project-notes/<slug>-project`, in the consumer's own repo and excluded by its `.gitignore`, so no decision list reads it and the classifier cannot name it in `contradicts`. The sound form of this decision: an operator ruling is written as kind `decision` in a box that the decision list of the watched repo reads. Which box is the operator's open A/B/C choice.

**Alternatives considered:**
- The external consumer owns a second decision ledger. Rejected: two records of one decision drift, and the IRON LAW "one way per job" holds in both repositories.
- codescout stores the consumer's operational state in a box. Rejected: polling state changes every few seconds and does not belong in git.

**Consequences:** Easier: one place to ask "what is in force", and a deviation always names a real key. Harder: the external consumer depends on the codescout read contract (see the read-contract decision of this box), and an index row goes stale when a key is superseded unless the external consumer follows `superseded_by`.

**Change scenario absorbed:** a decision is superseded in codescout; the consumer's next poll shows the new key without a migration of `consumer.db`.

**Revisit 2026-12-06 (the trigger below fired):** the operator ruled on the external consumer side (`consumer:d3a56cc`, `consumer:8d08c46`, read 2026-12-06). An operator ruling closed with `write_now` becomes an entry of kind `decision` in a collection `knowledge/mining/rulings` in the watched project's own repository, written only by the external consumer and only on that click (R2; R1, the gitignored `note`, and R3, the project's own design box, were rejected). This is the direction of this decision. Not built yet: the collection's readme, the case of a repository with no codescout boxes, and the removal of the old `note` path go into a supervisor design entry first. For codescout this means that, once built, a box `consumer` written by another process appears in every watched repository, this one included. The notes box (`project-notes`, `consumer/from-project`) stays a trial until 2026-12-15.

**Revisit when:** the operator picks Owner A, B or C in `consumer/docs/boxes/consumer/design/2026-12-01-monitoring-goes-through-each-project-s-own-boxes.md`, or the external consumer needs decisions from a repository that has no codescout boxes.

**Confidence:** medium-high.

**Scope:** Covers where decisions and tasks live for repositories the external consumer watches. It does not cover the consumer's notes box per project, nor the gate's tool lists.

**Unanchored:** a boundary proposal between two repositories; no code implements it yet.

**Why it matters later:** It decides whether the consumer's step 2 builds a table or an index. Build nothing in step 2 before the operator rules.

## Closed

**Promoted to:** knowledge/adr, entry 2026-12-08-codescout-boxes-are-the-one-record-of-decisions-and-tasks.
