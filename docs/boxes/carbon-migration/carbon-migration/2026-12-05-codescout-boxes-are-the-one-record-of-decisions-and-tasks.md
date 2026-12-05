---
kind: entry
status: open
title: codescout boxes are the one record of decisions and tasks; overseer.db keeps only operational state
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-05
---

**What happened or what I chose:** Proposed on 2026-12-05 after a read of the codescout-overseer boundary. The operator has not ruled yet.
- codescout boxes hold every decision and task of a repository. `overseer.db` (tables `decision`, `kv`, `summary`, deviations) holds only operational state: what the overseer saw, when, and what it asked.
- The overseer's planned step 2, the "decision ledger" (`overseer/docs/boxes/overseer/design/2026-12-03-the-overseer-is-the-operator-s-attention-layer...`), becomes an index: each deviation row links to the codescout decision key it deviates from. It does not copy the decision text or keep its own lifecycle.

**Alternatives considered:**
- The overseer owns a second decision ledger. Rejected: two records of one decision drift, and the IRON LAW "one way per job" holds in both repositories.
- codescout stores the overseer's operational state in a box. Rejected: polling state changes every few seconds and does not belong in git.

**Consequences:** Easier: one place to ask "what is in force", and a deviation always names a real key. Harder: the overseer depends on the codescout read contract (see the read-contract decision of this box), and an index row goes stale when a key is superseded unless the overseer follows `superseded_by`.

**Change scenario absorbed:** a decision is superseded in codescout; the overseer's next poll shows the new key without a migration of `overseer.db`.

**Revisit when:** the operator picks Owner A, B or C in `overseer/docs/boxes/overseer/design/2026-12-01-monitoring-goes-through-each-project-s-own-boxes.md`, or the overseer needs decisions from a repository that has no codescout boxes.

**Confidence:** medium-high.

**Scope:** Covers where decisions and tasks live for repositories the overseer watches. It does not cover the overseer's notes box per project, nor the gate's tool lists.

**Unanchored:** a boundary proposal between two repositories; no code implements it yet.

**Why it matters later:** It decides whether the overseer's step 2 builds a table or an index. Build nothing in step 2 before the operator rules.
