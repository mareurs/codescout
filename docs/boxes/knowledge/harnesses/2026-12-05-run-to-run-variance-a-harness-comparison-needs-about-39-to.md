---
kind: entry
status: live
title: 'Run-to-run variance: a harness comparison needs about 39 to 113 runs per arm'
benchmark: single ML-engineering task (XGBoost airline delays, AUC)
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- Codex CLI
- Pi
- OpenCode
- OpenClaw
- Hermes
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2609.33812
status_since: 2026-12-05
---

**Valid:** dated 2026-09-27

**Claim:** Ariño de la Rubia and Pafka, "Identical Runs, Different Results", arXiv 2609.33812v1, 2026-09-27. 584 runs of six harnesses on open-weight models. Run-to-run noise is larger than the gaps between harness-model pairings.

**Numbers:**
- Median pairing run-to-run SD 0.0107 AUC, larger than the 0.0095 spread between pairing means.
- Two runs of one pairing differ by 0.0147 AUC on average, 0.0285 at the ninth decile.
- Three-run comparisons put the weaker pairing ahead 28-44 % of the time.
- With 16 sd^2 / gap^2 per arm: roughly 39 to 113 runs per arm.
- Cited prior work (secondary): SWE-bench Verified single-run pass@1 shifts 2.2-6.0 points, SD above 1.5 points at temperature 0; a 2-point gain needs about 9 runs, a 1-point gain about 36.

**Caveats:** One task, not a coding benchmark suite; open-weight models only. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us.

**For codescout:** Size the repetitions of a codescout A/B from the measured SD before the run, with the same formula.
