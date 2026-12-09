---
kind: entry
status: superseded
title: Terminal-Bench 2.0 leaderboard ranks agent and model pairs with 95 % CIs
benchmark: Terminal-Bench 2.0
closed: 2026-12-05
created: 2026-12-05
entry_kind: benchmark
evidence: primary
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-05 live -> superseded codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/leaderboard/terminal-bench/2.0
status_since: 2026-12-05
---

**Valid:** dated 2026-12-05

**Claim:** Terminal-Bench, hosted by Stanford, Harbor and the Laude Institute. Each leaderboard row is a model and agent (harness) pair, with resolution rate, cost and tokens, and whiskers for the 95 % confidence interval. Each task runs in its own container, and tests check the final container state. A Terminal-Bench 4.1 table also exists on the same page. Harbor runs Claude Code, Codex CLI, OpenHands, Mini-SWE-Agent and Terminus 2 (arXiv 2601.11868, from the research worker's report, not re-read).

**Numbers:** None. The page loads its rows with JavaScript, so WebFetch saw only the column headers: RANK, MODEL, AGENT, RESOLUTION RATE, COST, TOKENS.

**Caveats:** The task count and the verified or self-reported status of each row are not established.

**For codescout:** It is the one public board found that ranks harnesses with cost and tokens per row. Read it with a browser (chrome-devtools) or from the harbor-framework repository.

## Closed

Replaced by [[2026-12-05-terminal-bench-2-0-board-142-rows-73-verified-frozen-since]], which has the rows from the board's read endpoint, and by [[2026-12-05-terminal-bench-4-1-board-70-rows-no-verified-flag-each-model]] for the current board.
