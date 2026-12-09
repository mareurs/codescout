---
kind: entry
status: answered
title: Why do HarnessTax and the disclosure paper disagree on harness versus model variance?
closed: 2026-12-06
created: 2026-12-05
entry_kind: question
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-06 live -> answered codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2612.05657
status_since: 2026-12-06
---

**Valid:** dated 2026-12-05

**Claim:** HarnessTax (arXiv 2612.05657) finds success SD 1.8 pp across harnesses against 15.9 pp across models. The disclosure paper (arXiv 2605.23950) finds harness variance 7.80x model variance. Li et al. (arXiv 2610.00917) find rankings that flip by up to 30 points with the harness.

**Possible reasons, not checked:** HarnessTax compares three production harnesses that are all mature; the other grids include weaker or research harnesses. The model sets differ in spread (frontier and small models against near-frontier peers). Task samples are 30-63 tasks with 1-3 attempts, which the variance paper says is too few.

**What would answer it:** the per-cell tables of both papers (HarnessTax Table 13 and Appendix B; the disclosure paper's grid), read in full.

## Closed

2026-12-06: answered from both papers' full HTML text (arxiv.org/html/2612.05657 and arxiv.org/html/2605.23950v1). The two results measure different grids, so they do not contradict each other.

| | HarnessTax (2612.05657) | Disclosure paper (2605.23950) |
|---|---|---|
| Harnesses | 3 production harnesses: Claude Code, Codex CLI, Pi (Cursor CLI on a subset) | 3 configurations of one harness, varied on purpose: H1 Minimal (no compression, no retry, no verification), H2 Improved, H3 Full |
| Models | 8, from Claude Haiku 4.5 to Claude Fable 5, plus GPT-5.6 Sol and Luna, Kimi K3 | 3, GPT-5.4, Kimi K2.6, GLM-5.1, "selected because they were tightly clustered on the LLM Stats coding leaderboard" |
| Tasks x runs | SWE-bench Lite 30x3, TB2 30x3, TB4 63x1, TB-Science 70x1 | SWE-bench Verified 100-task subset, 2 runs per cell, 50-step budget |
| Statistic | noise-adjusted SD: 1.8 pp across harnesses, 15.9 pp across models (pooled Lite, TB2, TB4) | raw population variance in pp2: mean HV 18.48, mean MV 2.37, ratio 7.80x |

Why the numbers differ:
1. The disclosure grid makes model spread small by choice (clustered models) and harness spread large by choice (a minimal harness with no retry against a full one). HarnessTax uses a wide model range and three mature harnesses.
2. The statistics differ. 7.80x is a variance ratio, about 2.8x in SD. HarnessTax's 15.9/1.8 is about 8.8x in SD the other way, about 78x in variance. This conversion is my arithmetic.
3. HarnessTax adjusts its SD for noise; the disclosure paper reports raw variances of two runs. Its run-level ratios are 8.72x and 6.76x (its Table 7).
4. Both papers limit their own claim. The disclosure paper: "We do not claim that the 7.80x ratio is universal", for "models with comparable frontier capability". HarnessTax cites it (Zhang et al. 2026c) as "the harness can matter as much as the model on long tasks among similarly capable models".

For codescout: a production-harness comparison (Claude Code with and without a tool set) is closer to the HarnessTax grid, so a success-rate gap is likely small and cost is the likely signal. Inference, not a measured result.
