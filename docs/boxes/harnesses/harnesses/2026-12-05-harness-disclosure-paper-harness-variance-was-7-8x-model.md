---
kind: entry
status: live
title: 'Harness disclosure paper: harness variance was 7.8x model variance in a controlled grid'
benchmark: Terminal-Bench 2, SWE-bench Pro, SWE-bench Verified
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- SEAL
- Claude Code
- SWE-agent
- AHE
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2605.23950v1
status_since: 2026-12-05
---

**Valid:** dated 2026-05-07

**Claim:** Zhang, Wang, Ge, Xu, Hamm, Reddy, "Stop Comparing LLM Agents Without Disclosing the Harness", arXiv 2605.23950v1, 2026-05-07. A score without its harness is not comparable.

**Numbers (the authors' own grid):**
- Harness variance is 7.80x model variance (8.72x and 6.76x in the two runs).
- Changing the harness moves GLM-5.1 by 13.0 pp and GPT-5.4 and Kimi K2.6 by 8.5 pp each; changing the model in one harness moves 2.5-5.0 pp.
- Model rankings reverse in 6 of 9 comparisons.

**Numbers (cited from other sources, so secondary):**
- SWE-bench Pro: Claude Opus 4.5 45.9 % under SEAL versus 55.4 % under Claude Code.
- SWE-bench Verified (Epoch AI): scaffold-only swings up to 11 pp for GPT-5 and 15 pp for Kimi K2 Thinking; Grok 4 58.6 % (SWE-agent) versus 72-75 % (xAI scaffold).
- Terminal-Bench 2: prompt, middleware and verification changes lift a fixed model from 52.8 % to 66.5 %.

**Caveats:** This result conflicts with HarnessTax, where harnesses spread success by SD 1.8 pp against 15.9 pp for models. See the open question on that conflict. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us.

**For codescout:** When we publish a codescout A/B number, name the harness, its version and its settings.
