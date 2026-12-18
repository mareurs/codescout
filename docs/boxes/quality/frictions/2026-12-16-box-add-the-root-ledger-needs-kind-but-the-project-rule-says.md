---
kind: entry
status: duplicate
title: 'box add: the root ledger needs --kind, but the project rule says ''codescout box add --title'' and the error comes only after the call; two retries'
closed: 2026-12-18
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:052e5d2f-e9d5-448d-81d5-0932a71d9736'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 052e5d2f-e9d5-448d-81d5-0932a71d9736
severity: low
status_since: 2026-12-18
tool: box add
---

**Triage 2026-12-17 (verified):** `codescout box add --title probe` on the root ledger answers `NOT DONE — no entry kind was given, and box runtime/runtime declares 8 entry kinds: note, question, idea, lesson, residual, script, decision, measurement`. The refusal names the kinds. No tracked file outside docs says `box add --title` without `--kind` (`git grep`), so the rule the entry cites is not found. Needs the text of that rule and the two retries; or a ruling that a kind-less add on a ledger takes a default kind.

**2026-12-18 (verified):** the rule is in the CLAUDE.md of a consuming project, not in this repository, which is why git grep here found nothing. It said `codescout box add --title "<line>"` for a friction of that project. That project's CLAUDE.md now says `--kind note` (its commit 45ebb0a2). Over 3 days to 2026-12-18, 15 of 30 agent and subagent calls of `box <*> add` across 22 projects failed with 'no entry kind was given'. Re-measure that signature one week after 2026-12-18; the default-kind ruling stays open.

## Closed

One case of FR-19 (2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals): box verbs do not share one vocabulary. The case is listed there and its count is in the FR-19 query; a fix and its re-measure go through FR-19.
