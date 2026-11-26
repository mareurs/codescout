---
kind: entry
status: duplicate
title: 'RC-56: The review said every RTD gate case records the rule it serves; only the 4 bool prompts do, and 3 of 21 name'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 duplicate created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-56
**Author:** 82cff72e
**Date:** 2026-09-28
**Fix:** a0b265cf (patch-id 2013104cfec03940d4ebfb144b0535420c7b0645)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** duplicate
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A claim covers exactly the population and procedure that produced it
**Reviewer:** peer session 3c5b02df (Claude, codescout-38)
**Source:** docs/superpowers/specs/2026-09-26-system1-base-rate-measurement-design.md § Amendment 7 (b)2 (R109)
**Title:** The review said every RTD gate case records the rule it serves; only the 4 bool prompts do, and 3 of 21 name no law

### RC-56 — The review said every RTD gate case records the rule it serves; only the 4 bool prompts do, and 3 of 21 name no law

**Valid:** dated 2026-09-28

**Missed:** the same review told its author that "each gate case in rule-tell-detection.md already records its 'rule served'", after reading one case: RTD-3's bool prompt. Only the four bool prompts (RTD-3, 8, 9 and 10) carry a "rule served" line. Every one of the 21 cases carries a `rule:` field, and three (RTD-8, RTD-9 and RTD-15) record that no law in the corpus names their tell (`docs/evals/rule-tell-detection.md:465`), so `uncovered` is their expected answer.
**Found by:** the measurement's author, checking the premise before revising R109.
**Lesson:** an instance of `eval-design` § *A claim covers exactly the population and procedure that produced it*: one member read, the population claimed. Here it also changed the recommendation's reach, because three cases have no specific lesson to agree on.
