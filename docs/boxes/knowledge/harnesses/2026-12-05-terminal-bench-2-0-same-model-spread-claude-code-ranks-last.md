---
kind: entry
status: superseded
title: 'Terminal-Bench 2.0 same-model spread: Claude Code ranks last or near last among verified harnesses'
benchmark: Terminal-Bench 2.0
closed: 2026-12-05
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- Codex CLI
- Terminus 2
- OpenHands
- Mini-SWE-Agent
- Gemini CLI
- Droid
- Goose
- OpenCode
- Letta Code
- Junie CLI
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-05 live -> superseded codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/leaderboard/terminal-bench/2.0
status_since: 2026-12-05
---

**Valid:** dated 2026-05-14

**Claim:** On Terminal-Bench 2.0, one model's score moves by 3 to 21 pp across harnesses. The biggest spreads come from unverified third-party rows. Among verified rows only, the spread is smaller, and the vendor harness is not reliably best: Claude Code is last or near last for each Claude model, and Codex CLI is the best verified row for each GPT model it ran.

**Numbers (accuracy ± CI half-width; V = verified):**

| Model | Rows (harness: accuracy) | Spread |
|---|---|---|
| Claude Opus 4.6 | Meta-Harness 76.4, Capy 75.3, Terminus-KIRA 74.7, TongAgents 71.9, Droid 69.9, Crux 66.9, Mux 66.5, Terminus 2 62.9 V, Claude Code 2.1.34 58.0 ± 2.9 V | 18.4 |
| Claude Opus 4.5 | Droid 63.1, Letta Code 59.1, Mux 58.4, Terminus 2 57.8 V, Goose 54.3, Claude Code 2.0.72 52.1 V, OpenHands 51.9 V, OpenCode 51.7 | 11.5 |
| Claude Sonnet 4.5 | CAMEL-AI 46.5, Goose 43.1, Terminus 2 42.8 V, OpenHands 42.6 V, Mini-SWE-Agent 42.5 V, Claude Code 2.0.31 40.1 V | 6.5 |
| Claude Haiku 4.5 | Goose 35.5, Mini-SWE-Agent 29.8 V, Terminus 2 28.3 V, Claude Code 27.5 V, OpenHands 13.9 V | 21.6 |
| Claude Opus 4.1 | Terminus 2 38.0 V, OpenHands 36.9 V, Mini-SWE-Agent 35.1 V, Claude Code 34.8 V | 3.1 |
| GPT-5 | Codex CLI 49.6 V, OpenHands 43.8 V, Terminus 2 35.2 V, Mini-SWE-Agent 33.9 V | 15.7 |
| GPT-5.2 | Droid 64.9, Codex CLI 62.9 V, Mux 60.7, Terminus 2 54.0 V | 10.9 |
| GPT-5.3-Codex | SageAgent 78.4, Droid 77.3, ... Simple Codex 75.1 V, ... Terminus 2 64.7 V | 13.7 |
| Gemini 2.5 Pro | Terminus 2 32.6 V, Mini-SWE-Agent 26.1 V, Gemini CLI 19.6 V, OpenHands 16.4 V | 16.2 |
| Gemini 3.1 Pro | TongAgents 80.2, Terminus-KIRA 74.8, Gemini CLI 0.35.0 61.4 ± 4.1 | 20.9 |

- Verified-only gaps, Claude Code against the best verified row of the same model: Opus 4.6 -4.9 (vs Terminus 2), Opus 4.5 -5.7, Sonnet 4.5 -2.7, Haiku 4.5 -2.3, Opus 4.1 -3.2. Each gap is about the size of one or two CI half-widths (about 2.5-2.9 pp).
- Gemini CLI is below Terminus 2 and Mini-SWE-Agent for Gemini 2.5 Pro (verified rows).

**Caveats:** CIs overlap for most verified pairs, so a single gap may not be significant. Claude Code rows use older versions (2.0.31, 2.0.72, 2.1.34). Third-party rows are self-reported. This agrees with HarnessTax ([[2026-12-05-harnesstax-for-a-fixed-model-the-harness-changes-cost-far]]): verified harness gaps are small; and with Li et al. ([[2026-12-05-model-harness-interactions-the-best-harness-depends-on-the]]): Claude Code trails a generic harness on Terminal-Bench.

**For codescout:** A Terminal-Bench gain from a better harness is real but mostly 2-6 pp in verified rows. A codescout A/B in Claude Code must beat that noise band, so it needs the repetitions from [[2026-12-05-run-to-run-variance-a-harness-comparison-needs-about-39-to]].

## Closed

The 2.0 numbers stand, but 28 of the 89 tasks of 2.0 were defective, and the repairs raised Claude Code with Opus 4.6 by 12.1 pp, the largest gain shown. On 2.1, Claude Code beats Terminus 2 for both Claude models that ran in both: [[2026-12-05-on-repaired-terminal-bench-2-1-and-on-harbor-index-the]].
