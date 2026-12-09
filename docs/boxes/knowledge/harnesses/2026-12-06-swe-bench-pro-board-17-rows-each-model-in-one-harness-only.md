---
kind: entry
status: live
title: 'SWE-bench Pro board: 17 rows, each model in one harness only (Claude Code, Codex, mini-swe-agent)'
benchmark: SWE-bench Pro
created: 2026-12-06
entry_kind: benchmark
evidence: primary
harnesses:
- Claude Code
- Codex
- mini-swe-agent
log:
- '2026-12-06 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-06
source: https://labs.scale.com/leaderboard/swe_bench_pro_public_v2
status_since: 2026-12-06
---

**Valid:** read 2026-12-06 from https://labs.scale.com/leaderboard/swe_bench_pro_public_v2 (page update dated September 22, 2026). The extracted rows are attached.

**Claim:** the SWE-bench Pro board lists 17 rows. Each row names one model and one harness in brackets: Claude Code, Codex or mini-swe-agent. No model appears under two harnesses, so the board gives no same-model harness comparison.

**Rows (rank, model, harness, effort, score):** 1 Claude Opus 5 (Claude Code) xhigh 98.00; 2 Claude Fable 5.1 (Claude Code) high 92.20; 3 Gemini 4 Argon (mini-swe-agent) high 92.16; 4 GPT 6 Astra (Codex) high 90.20; 4 Muse Wonder 1.0 (mini-swe-agent) xhigh 90.20; 6 Claude Sonnet 5 (Claude Code) xhigh 88.20; 6 Kimi K3 (mini-swe-agent) max 88.20; 8 GPT 5.6 Terra (Codex) xhigh 86.30; 8 Inkling 2 Small (mini-swe-agent) xhigh 86.27; 9 MiniMax M3.1 Flash (mini-swe-agent) xhigh 84.31; 10 GLM 5.3 (mini-swe-agent) max 84.30; 11 GPT 5.6 Sol (Codex) xhigh 82.40; 12 Muse Spark Open (mini-swe-agent) xhigh 82.35; 13 Claude Sonnet 5.5 (mini-swe-agent) xhigh 70.59; 14 Gemini 3.8 Flash (mini-swe-agent) high 58.80; 15 Inkling (mini-swe-agent) xhigh 56.90; 16 Claude Haiku 5.5 (mini-swe-agent) high 52.94±13.01; 17 Claude Haiku 4.5 (Claude Code) xhigh 25.50.

**Caveats:**
- The page text shows a "FullHARD" toggle before the table, and the static HTML does not say which view the rows belong to. Several scores are multiples of 1/51 (92.16, 86.27, 84.31, 82.35, 70.59, 52.94), which fits a set of 51 tasks; this is my inference, not a statement of the page.
- The legend: grayed rows ran with a capped cost and a 50-turn limit; all others uncapped with a 250-turn limit. The static text does not show which rows are grayed. The page has no verified or self-reported flag.
- The page update says the agent phase reaches only the model endpoint (web tools off), and every diff is re-graded on a pristine image.

**The only same-model SWE-bench Pro comparison found:** arXiv 2605.23950 (section 3, citing the Morph leaderboard, its ref [25]) reports Claude Opus 4.5 at 45.9 % under the standardized SEAL scaffold and 55.4 % under Claude Code, and the six leading models spanning 41.0-45.9 % under SEAL. Evidence: secondary; the Morph leaderboard itself was not read.
