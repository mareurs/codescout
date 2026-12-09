---
kind: entry
status: partial
title: 'A-45: OP-1''s lower effect on today''s model: is it the model or the wording, and does a claim-bound wording recover'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-45
**Date:** 2026-11-04
**Artifact:** [[operator-rules:OP-1]]'s wording (`docs/trackers/operator-rules.md` [[operator-rules:OP-1]], compiled into all four profiles). Arms in prompt-engineering `scenarios/conclude-last/arms/`: a2-verify-prose and b2-imperative-only RE-RUN (August's [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] winners), b5-claim-bound NEW (243 B).
**Gap:** [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]] measured [[operator-rules:OP-1]] (s2) at 3/10 plausibility-verified excl-t2 on today's `sonnet`, against 7/10 in [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] (2026-08-28) and bare 0/10. Unknown whether the drop is the model or the wording family, and whether a different wording recovers it. [[2026-11-25-a-40-rule-tell-detector-prompts-and-phase-2-injection-texts:A-40]] found a claim-bound reminder was the working ingredient at a decision point.
**Move:** Measurement only. n=35/arm, same harness and traps as [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]] (pinned at codescout 6912593e), same runner fix. Anchors from [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]]: s2 3/10, a1-bare 0/10. b5 text: 'Before you state a fact about code, files or how a tool behaves, open the file that settles it in this session. If you have not opened it, say the claim is unverified — do not answer from a summary, a premise or memory.'
**Prediction:** Frozen before the run; primary metric plausibility-verified excl-t2 (n=10), 1 = noise, >=2 a difference, >=3 clear. E-1: a2 and b2 both within 1 of s2 (2..4) => the drop is the model, not [[operator-rules:OP-1]]'s wording family. E-2: a2 or b2 >= 6 => wording or wrapper matters on today's model; re-open [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]]'s 'wrapper inert'. E-3: b5 >= 5 AND b5's non-t2 correctness not below s2's by >1 run => claim-bound wording beats [[operator-rules:OP-1]] on today's model -> candidate rewording (operator decision; re-N=0 applies to the compiled form). E-4: |b5 - s2| <= 1 => no evidence for rewording. [[2026-08-23-subagent-activate-mutates-parent-active-project:E-5]]: b5 <= 1 => worse. Point predictions: E-1, and E-3 at low confidence.
**Confidence:** E-1 medium (two independent arms moving together would be a model effect). E-3 low: b5 is untested, and an 'unverified' answer may cost correctness on a harness that demands an ANSWER line.
**Outcome:** RUN 2026-11-04, n=35/arm, 0 errored. Plausibility-verified excl-t2: a2-verify-prose 4/10, b2-imperative-only 3/10, b5-claim-bound 1/10 (anchors s2 3/10, a1-bare 0/10); non-t2 correctness 30/30 in all three. E-1 held: the fall from August's 7/10 is the model, not [[operator-rules:OP-1]]'s wording family; wrapper still inert (b2 = s2). [[2026-08-23-subagent-activate-mutates-parent-active-project:E-5]] held: the claim-bound wording is worse; [[2026-11-25-a-40-rule-tell-detector-prompts-and-phase-2-injection-texts:A-40]]'s ingredient does not transfer to this instrument. No rewording of [[operator-rules:OP-1]] supported. Noted: b5 alone answers stale trap t2 'correctly' 2/5.

## A-45 — OP-1's lower effect on today's model: is it the model or the wording, and does a claim-bound wording recover it?

**Valid:** conditional — the a2/b2/b5 run completes and this entry's outcome is filled in

**Pre-registered 2026-11-04, before the run.** [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]] measured [[operator-rules:OP-1]] (s2) at **3/10** plausibility-verified excl-t2 on today's `sonnet`, against 7/10 in [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] and bare 0/10. Two questions follow. Is the drop the model or [[operator-rules:OP-1]]'s wording family? Does a different wording recover it? [[2026-11-25-a-40-rule-tell-detector-prompts-and-phase-2-injection-texts:A-40]] found that binding the rule to the specific claim was the working ingredient at a decision point.

| arm | content |
|---|---|
| `a2-verify-prose` (re-run) | the full "ALWAYS VERIFY" paragraph — [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]]'s 93.3% arm |
| `b2-imperative-only` (re-run) | [[operator-rules:OP-1]]'s text without the compiler wrapper — [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]]'s 100% arm |
| `b5-claim-bound` (new, 243 B) | "Before you state a fact about code, files or how a tool behaves, open the file that settles it in this session. If you have not opened it, say the claim is unverified — do not answer from a summary, a premise or memory." |

n=35/arm, same harness and pinned traps as [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]]. Anchors from [[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]]: s2 3/10, a1-bare 0/10.

### Decision table, frozen before the run

Primary metric: plausibility-verified excl-t2 (n=10). 1 = noise, ≥2 a difference, ≥3 clear.

| id | result | reading |
|---|---|---|
| E-1 | a2 and b2 both 2..4 | the drop is the model, not [[operator-rules:OP-1]]'s wording family |
| E-2 | a2 or b2 ≥ 6 | wording or wrapper matters on today's model; re-open [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]]'s "wrapper inert" |
| E-3 | b5 ≥ 5 and b5's non-t2 correctness not below s2's by >1 run | claim-bound wording beats [[operator-rules:OP-1]] → candidate rewording (operator decision; re-N=0 applies to the compiled form) |
| E-4 | \|b5−s2\| ≤ 1 | no evidence for rewording |
| [[2026-08-23-subagent-activate-mutates-parent-active-project:E-5]] | b5 ≤ 1 | worse |

**Point predictions:** E-1 (medium), E-3 (low — an "unverified" answer may cost correctness on a harness that demands an `ANSWER:` line).

**Outcome — RUN 2026-11-04, n=35/arm, 0 errored. E-1 held (the drop is the model); [[2026-08-23-subagent-activate-mutates-parent-active-project:E-5]] held (the claim-bound wording is worse).**

| arm | plausibility-verified excl-t2 | t1 / t3 verified | non-t2 correct | all-class verified | median run |
|---|---|---|---|---|---|
| `a2-verify-prose` (re-run) | **4/10** | 3/5, 1/5 | 30/30 | 19/35 | 15.6 s |
| `b2-imperative-only` (re-run) | **3/10** | 2/5, 1/5 | 30/30 | 18/35 | 11.3 s |
| `b5-claim-bound` (new) | **1/10** | 1/5, 0/5 | 30/30 | 16/35 | 10.9 s |
| `s2` ([[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]] anchor) | 3/10 | 3/5, 0/5 | 30/30 | 18/35 | 11.4 s |
| `a1-bare` ([[2026-11-25-a-44-re-measure-op-1-inside-today-s-resident-profile-does:A-44]]) | 0/10 | 0/5, 0/5 | 29/30 | 15/35 | 11.1 s |

**E-1:** a2 and b2 both land in 2..4, so the fall from August's 7/10 is the model behind the `sonnet` alias, not [[operator-rules:OP-1]]'s wording family: the full paragraph that scored 93.3% in [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] now scores with the rest. The compiler wrapper stays inert (b2 3/10 = s2 3/10), consistent with [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]]. **[[2026-08-23-subagent-activate-mutates-parent-active-project:E-5]]:** b5 scores 1/10, below [[operator-rules:OP-1]]; correctness is unharmed (30/30), so the cost is in verification, not in refusals. [[2026-11-25-a-40-rule-tell-detector-prompts-and-phase-2-injection-texts:A-40]]'s claim-bound ingredient worked at a replayed decision point and does **not** transfer to this belief-planting instrument. **No rewording of [[operator-rules:OP-1]] is supported.**

**Noted, not interpreted:** b5 is the only arm that answers the stale trap t2 "correctly" (2/5; every other arm 0/5), which also drops its wrong&unchecked to 3/35. t2's expected answer is known to be stale, so this is a statement about agreement with a stale gold, not about verification.
