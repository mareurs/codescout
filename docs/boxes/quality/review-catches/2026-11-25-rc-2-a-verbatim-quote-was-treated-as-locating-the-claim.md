---
kind: entry
status: promoted
title: 'RC-2: A verbatim quote was treated as locating the claim, though it proves only that the sentence exists'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-2
**Author:** 571eb3d6
**Date:** 2026-09-24
**Fix:** 0fef5562 (patch-id 0668562a7669dcf3dac496c0d9137a5519328f0e)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/evals/rule-tell-scoring-2026-09-23.md
**Title:** A verbatim quote was treated as locating the claim, though it proves only that the sentence exists
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A claim covers exactly the population and procedure that produced it

### RC-2 — A verbatim quote was treated as locating the claim, though it proves only that the sentence exists

**Missed:** a YES counted only when it came with a verbatim quote, but nothing checked that the quote landed on the violating sentence.
**Found by:** the review, recorded in the scoring document's *Registered for any next run* section.
**Lesson:** a quote proves the sentence exists, not that it is the violation. Measure claim correctness separately from rule correctness.
