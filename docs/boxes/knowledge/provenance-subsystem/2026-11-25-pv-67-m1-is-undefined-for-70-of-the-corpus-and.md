---
kind: entry
status: open
title: 'PV-67: M1 is undefined for 70% of the corpus, and systematically for the small sessions'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-67
**Type:** hazard
**Status:** open
**Priority:** med
**Title:** M1 is undefined for 70% of the corpus, and the undefined part is systematically the small sessions
**Detail:** Round 15 measured 444 sessions but could only compute utilisation for 134. `detect_repo()` finds no known repository root in 310 of them, and without a repo there is no symbol vocabulary, so `is_specific()` — the classifier every metric rests on — is undefined. Skipping is the only honest option, but the skipped set is NOT random: by band, measurable/total is S 8/304, M 13/15, L 32/36, XL 75/79, XXL 6/10. Small sessions are almost entirely unmeasurable while large ones are almost fully measurable, so every M1 figure describes a large-session-skewed subset (75 of the 134 measured sessions are XL). Repo mix of the measurable part: backend-kotlin 63, codescout 31, MRV-poc 13, prompt-engineering 8, eduplanner-ui 7, ie-pal-engine 5, researcher 4. This is not new to round 15 — every M1 number this programme ever produced carried it, invisibly, because the denominator was never printed. It is the same class as [[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]] (what can this metric not see) applied to COVERAGE rather than to content. OPEN: either build vocabularies for the remaining repos, or state the domain restriction explicitly wherever M1 is quoted — 'coding sessions in eight indexed repositories', not 'sessions'.
**Evidence:** [[2026-11-25-pv-66-full-population-re-run-what-actually-changed-and-what:PV-66]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-67 — M1 is undefined for 70% of the corpus, and systematically for the small sessions
`hazard` · **open**
