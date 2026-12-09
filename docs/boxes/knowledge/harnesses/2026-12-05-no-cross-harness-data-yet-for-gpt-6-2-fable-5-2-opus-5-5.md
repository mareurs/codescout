---
kind: entry
status: live
title: No cross-harness data yet for GPT-6.2, Fable 5.2, Opus 5.5 beyond one HarnessTax cell, or Gemini 4
benchmark: Terminal-Bench 3.0, 4.0, 4.1
created: 2026-12-05
entry_kind: question
evidence: primary
harnesses:
- Claude Code
- Codex
- Antigravity CLI
- Terminus 2
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/leaderboard/terminal-bench/2.0
status_since: 2026-12-05
---

**Valid:** dated 2026-12-05

**Claim:** For the newest models, no public source found on 2026-12-05 compares two harnesses. Each one appears only in its vendor's harness.

**Numbers (from the Terminal-Bench board snapshots attached to [[2026-12-05-terminal-bench-4-1-board-70-rows-no-verified-flag-each-model]] and [[2026-12-05-on-repaired-terminal-bench-2-1-and-on-harbor-index-the]]):**
- On the 3.0, 4.0 and 4.1 boards, no model appears under two harnesses, and Terminus 2 has no row. The neutral control harness of the 2.x boards is gone.
- Opus 5.5, Sonnet 5.5, Haiku 5.5 and Fable 5.2: Claude Code only. GPT-6.2 Astra and Sol: Codex only. Gemini 4 Argon, Carbon, Hydrogen and Neon: Antigravity CLI only.
- The one cross-harness number for a 5.5-generation model: HarnessTax (arXiv 2612.05657), Opus 5.5 on Terminal-Bench 2.0, Codex 85.6 % against Claude Code 78.9 %, with different outcomes on only 4 of 30 tasks ([[2026-12-05-harnesstax-for-a-fixed-model-the-harness-changes-cost-far]]).
- The newest models in the fixed-model studies found: Opus 5 and GPT-6 Astra (arXiv 2610.00917), and Fable 5, Opus 5.5, GPT-5.6 Sol and Luna (HarnessTax).

**Why (inferred, not stated by any source):** Fable 5.2 (board date 2026-11-09) and GPT-6.2 (2026-11-17) are a few weeks old; a paper needs months. Since 3.0 the board gets vendor submissions, and no one has submitted a Terminus 2 run of these models.

**Unverified leads (search summary only, pages not read):** OS-Bench https://arxiv.org/pdf/2610.19368 (OpenHands leads for Opus 4.8 and Sonnet 5; Claude Code leads for GPT-5.6 Sol and Luna); PatentAgentBench https://arxiv.org/pdf/2610.35031 (Claude Code best on average over six models); TxBench-PP https://arxiv.org/pdf/2606.19245 (Pi above Claude Code and Codex); https://github.com/d1-m4ss/harness-benchmark (Pi, Codex, Claude Code, OpenCode at a fixed model).

**What would answer it:** a new paper or board row, or our own run: Harbor runs Terminus 2 and the vendor CLIs on the same task set, so a Terminus 2 against Claude Code run of Fable 5.2 or Opus 5.5 on a Terminal-Bench 4.1 subset is possible.
