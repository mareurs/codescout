---
kind: entry
status: inbox
title: 'box add: the root ledger needs --kind, but the project rule says ''codescout box add --title'' and the error comes only after the call; two retries'
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:052e5d2f-e9d5-448d-81d5-0932a71d9736'
session: 052e5d2f-e9d5-448d-81d5-0932a71d9736
severity: low
status_since: 2026-12-16
tool: box add
---

**Triage 2026-12-17 (verified):** `codescout box add --title probe` on the root ledger answers `NOT DONE — no entry kind was given, and box runtime/runtime declares 8 entry kinds: note, question, idea, lesson, residual, script, decision, measurement`. The refusal names the kinds. No tracked file outside docs says `box add --title` without `--kind` (`git grep`), so the rule the entry cites is not found. Needs the text of that rule and the two retries; or a ruling that a kind-less add on a ledger takes a default kind.
