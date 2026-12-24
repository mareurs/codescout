---
kind: entry
status: done
title: 'codescout-consumer-boundary: the decision-ledger index already exists; operator rulings are notes that no decision list reads'
closed: 2026-12-24
created: 2026-12-05
entry_kind: friction
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Decision [[2026-12-05-codescout-boxes-are-the-one-record-of-decisions-and-tasks]] said the consumer's step 2 "becomes an index: each deviation row links to the codescout decision key". The code already has that index: `deviation.contradicts` (`consumer/src/db.ts:54`) holds a key from the watched repo's `box decisions --json`, and `consumer/src/deviations/classify.ts:81` drops a key not on that list. The real gap is elsewhere: a "rule" closed as `write_now` writes an entry of kind `note` (`consumer/src/deviations/types.ts:52`) into `project-notes/<slug>-project` in the consumer's own repo, which `.gitignore:25` excludes. `box decisions` in the external consumer lists only `design` (12) and `runtime` (1). Three entries titled "Operator decision: ..." / "Operator preference: ..." have `entry_kind: note`. So the classifier can never name an operator ruling in `contradicts`, which is the stated purpose of step 2.

**What I did:** Revised the decision entry: the one-record rule stands, and the gap is that an operator ruling must be written as kind `decision` in a box that the decision list reads. Which box is the operator's open A/B/C choice.

**Worth keeping:** Before proposing a link between two stores, read the consumer's schema for a column that already holds the key; the open question is usually what feeds it.

## Closed

Learned: the rule or the fact is written where the evidence points. Cited by lesson [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]].

Evidence: [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]]
