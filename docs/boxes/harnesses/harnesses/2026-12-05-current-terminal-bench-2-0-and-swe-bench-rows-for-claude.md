---
kind: entry
status: answered
title: Current Terminal-Bench 2.0 and SWE-bench rows for Claude Code, Codex, OpenHands, Droid and Warp
benchmark: Terminal-Bench 2.0, SWE-bench Verified, SWE-bench Pro, Aider polyglot
closed: 2026-12-06
created: 2026-12-05
entry_kind: question
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-06 live -> answered codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
status_since: 2026-12-06
---

**Valid:** dated 2026-12-05

**Claim:** We have no current leaderboard rows. Rows of interest: Claude Code, Codex CLI, OpenHands, Droid, Warp, Junie, Gemini CLI, OpenCode, Amp, Cursor, on Terminal-Bench 2.0, SWE-bench Pro and Aider polyglot, with the verified or self-reported status of each row.

**Rejected lead:** the research worker reported "Claude Opus 4.7: 61.2 % in Claude Code versus 53.1 % in OpenHands" from a search snippet of arXiv 2602.12670 (SkillsBench). The abstract page names no model or harness and holds neither number. Not filed as a finding.

**What would answer it:** the tbench.ai leaderboard read in a browser; the harbor-framework repository data; https://labs.scale.com/leaderboard/swe_bench_pro_public_v2 (an earlier memory, research/harder-task-benchmarks-20261104, saw Opus 5 + Claude Code xhigh at 98.00 there).

## Now

2026-12-05: the Terminal-Bench part is answered. Terminal-Bench 2.0 rows: [[2026-12-05-terminal-bench-2-0-board-142-rows-73-verified-frozen-since]]; the same-model harness spread: [[2026-12-05-terminal-bench-2-0-same-model-spread-claude-code-ranks-last]]; the current 4.1 board: [[2026-12-05-terminal-bench-4-1-board-70-rows-no-verified-flag-each-model]]. Still open: SWE-bench Pro and Aider polyglot rows per harness. Warp has 3 Terminal-Bench 2.0 rows, all with 'Multiple' as the model (50.1 to 61.2), so no same-model comparison exists for it. Junie CLI has one 'Multiple' row (71.0) and one Gemini 3 Flash row (64.3, unverified), against Terminus 2 51.7 (verified) and Gemini CLI 47.4 (unverified) on that model.

## Closed

2026-12-06: answered from the boards themselves.
- Terminal-Bench: see the Now section above.
- SWE-bench Pro: [[2026-12-06-swe-bench-pro-board-17-rows-each-model-in-one-harness-only]]. 17 rows in Claude Code, Codex or mini-swe-agent; no model under two harnesses. The one same-model pair found is secondary: Claude Opus 4.5, SEAL 45.9 % against Claude Code 55.4 % (arXiv 2605.23950, citing the Morph leaderboard).
- Aider polyglot: https://aider.chat/docs/leaderboards/ (read 2026-12-06) says "last updated November 20, 2025"; the newest row date in the page is 2025-10-03. Every row's command is `aider --model ...`, so each row is a model in the Aider harness. It gives no harness comparison, and it is stale.
