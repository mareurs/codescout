---
kind: entry
status: duplicate
title: 'box close refuses --text body -: the field add takes is body, the one close takes is reason, and close has only one text field'
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9d56d5a3-7ff3-49d2-aed8-b677b149a1e1
severity: low
status_since: 2026-12-18
tool: codescout box close
---

Reproduction: `echo "<why>" | codescout box <collection> close <key> fixed --text body -` gives "NOT DONE — `body` is not a key of `close`; the keys are: status, text (or reason)". The agent took `body` from the `add` form it had just used. `close` has one free-text field, so the intent is clear; ADR 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it suggests taking it with a `note:` line. Same family as 2026-12-18-box-scratch-add-close-21-refusals-in-3-days-pass-the-text (inline text), which was the first refusal of this same call.

## Closed

One case of FR-19 (2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals): box verbs do not share one vocabulary. The case is listed there and its count is in the FR-19 query; a fix and its re-measure go through FR-19.
