---
kind: entry
status: live
title: 'HarnessTax: for a fixed model, the harness changes cost far more than success'
benchmark: SWE-bench Lite, Terminal-Bench 2.0, Terminal-Bench 4.0, TB-Science 0.1
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- Codex CLI
- Pi
- Cursor CLI
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2612.05657
status_since: 2026-12-05
---

**Valid:** dated 2026-12-03

**Claim:** Pan, Yang, Arabzadeh, Chiang, Stoica, Zaharia (UC Berkeley, Arena), arXiv 2612.05657v1, 2026-12-03. Across 8 models in Claude Code, Codex CLI and Pi, the harness moves cost, not success. The authors call the extra cost the harness tax.

**Numbers:**
- Runs: 7,092 in the main comparison; 11,887 released. SWE-bench Lite and TB2 are 30 tasks x 3 attempts; TB4 is 63 x 1; TB-Science is 70 x 1 (6 models).
- Success-rate spread: SD 1.8 pp across harnesses versus 15.9 pp across models.
- Cost spread: a factor of 1.5 across harnesses versus 3.0 across models.
- Success gaps detectable in 2 of 72 comparisons, none after Holm correction. Cost gaps detectable in 51 of 72 (37 after Holm).
- Harness tax over the 36 comparisons with similar success: median 1.33x, maximum 5.1x.
- The provider's own harness costs more than Pi in 17 of 21 comparisons and never shows a detectable success lead over the best alternative.
- Pi (4 tools) is on the cost-success Pareto frontier on every benchmark.
- Opus 5.5 on TB2: Codex 85.6 % versus Claude Code 78.9 %, but outcomes differ on only 4 of 30 tasks.

**Caveats:** 30-task samples are small. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us. Only the first 100,000 of 239,756 characters were read; the CI table (Table 13) was not.

**For codescout:** A harness study measures cost per solved task, not only pass rate. Our A/B evals should report both, with CIs.
