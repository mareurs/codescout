---
kind: entry
status: promoted
title: 'RC-45: The gate''s claim took the first unit of highest P, so a float-saturated tie at 1.0 quoted an innocent sentence'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-45
**Author:** 82cff72e
**Date:** 2026-09-27
**Fix:** 5a477c51 (patch-id 0f92d94f10cf7ef443b9abbf584834cd83901c24)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Opus review subagent (claude-opus-5-5)
**Source:** docs/evals/phase1b-local-classifier-preregistration.md (Step 5's script)
**Title:** The gate's claim took the first unit of highest P, so a float-saturated tie at 1.0 quoted an innocent sentence
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A threshold decision is only as sound as the numbers it compares

### RC-45 — The gate's claim took the first unit of highest P, so a float-saturated tie at 1.0 quoted an innocent sentence

**Missed:** `sig(z/T)` rounds to 1.0 for z/T above about 36.8. At T = 0.25, which three heads use, two confident units tie, and `max` took the first, an innocent sentence in every span text.
**Found by:** reproduced on the real `span-semicolon` text: logits 12, 30 and 5 fail the span gate.
**Outcome:** fixed by taking the argmax of the raw logit. P and every fire decision are unchanged. No tie occurred in the gate run.
**Lesson:** an argmax over saturating probabilities ties. Choose by the raw score, and record ties.
