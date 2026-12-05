---
kind: entry
status: live
title: 'Model-harness interactions: the best harness depends on the model and the task'
benchmark: TUA-Bench, ALE-CLI, Terminal-Bench 4 (63-task subset)
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- OpenHands
- DeepSeek Harness
- Pi
- openJiuwen
- Codex CLI
- Claude Code
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2610.00917v1
status_since: 2026-12-05
---

**Valid:** dated 2026-10-01

**Claim:** Li et al. (NTU Singapore), arXiv 2610.00917v1, 2026-10-01. In a grid of 4 configurable harnesses x 5 models x 3 benchmarks, plus Codex+GPT and Claude Code+Claude, model rankings flip with the harness.

**Numbers (mean reward, Terminal-Bench 4 subset of 63 tasks):**

| Model | OpenHands | DSH | Pi | openJiuwen | Codex | Claude Code |
|---|---|---|---|---|---|---|
| Claude Opus 5 | 0.5714 | 0.3492 | 0.3016 | 0.4127 | - | 0.4921 |
| GPT-6 Astra | 0.4921 | 0.5238 | 0.6032 | 0.5397 | 0.5556 | - |

- Claude beats GPT by 7.94 points under OpenHands but trails by 30.16 points under Pi.
- Claude Code is Claude's best harness on TUA-Bench (0.6889) and ALE-CLI (0.5428) but trails OpenHands on Terminal-Bench by 7.94 points.
- GPT on TB4: 60.32 % with Pi at $4.66 per task, versus 52.38 % with DSH at $19.94.
- Proposed mechanism: fit depends on whether the harness gives failures back to the model as usable feedback.

**Caveats:** One counted run per task. OpenHands limits were raised to 1M context and 128K output. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us.

**For codescout:** A codescout benefit measured in one harness need not hold in another. The cross-harness smoke in [[2026-12-04-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]] should report per-harness results, not a pooled number.
