---
kind: entry
status: live
title: 'Terminal-Bench 2.0 board: 142 rows, 73 verified, no rows since its copy to the Harbor hub on 2026-08-28'
benchmark: Terminal-Bench 2.0
created: 2026-12-05
entry_kind: benchmark
evidence: primary
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-05 edited:title codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/leaderboard/terminal-bench/2.0
status_since: 2026-12-05
---

**Valid:** dated 2026-05-14

**Claim:** The Terminal-Bench 2.0 board ranks agent (harness) and model pairs, each with accuracy and a 95 % CI half-width. Each row has a `verified` flag: 73 of 142 rows are verified, 69 are not. Every row was created on 2026-08-28, when the board was copied to the Harbor hub ("seeded from tbench.ai"), and no row was added since. Newer versions replaced it: see [[2026-12-05-terminal-bench-is-versioned-like-software-2-0-2-1-3-0-4-0-4]]. The site's default board is Terminal-Bench 4.1.

**Numbers (top rows, accuracy ± CI half-width):**

| Rank | Harness | Model | Accuracy | Verified |
|---|---|---|---|---|
| 1 | NexAU-AHE | GPT-5.5 | 84.7 ± 2.1 | no |
| 2 | LemonHarness 1.0.0 | Multiple | 84.5 ± 2.6 | no |
| 3 | Capy | GPT-5.5 | 83.1 ± 2.1 | no |
| 4 | Codex CLI 0.121.0 | GPT-5.5 | 82.2 ± 2.2 | yes |
| 10 | Droid | GPT-5.3-Codex | 77.3 ± 2.2 | no |
| 22 | Junie CLI 507.2 | Multiple | 71.0 ± 2.9 | no |
| 40 | Gemini CLI 0.35.0 | Gemini 3.1 Pro | 61.4 ± 4.1 | no |

The highest verified row is Codex CLI with GPT-5.5 (rank 4). Each row also names `agent_version`, `integration_method`, `model_providers` and `source_url`.

**How to refresh:** the page loads its rows in the browser, so WebFetch sees only headers. The page's own JavaScript calls a public read endpoint; this call returns the same JSON:
`curl -s -X POST -H 'Content-Type: application/json' -d '{"package":"terminal-bench/terminal-bench-2","name":"2-0"}' https://ofhuhcpkvzjlejydnvyd.supabase.co/functions/v1/leaderboard-read`
The snapshot of 2026-12-05 is attached to this entry as `tb2.json`.

**Caveats:** The `date` field is the same for all rows of one model, so it is probably the model's date, not the submission date (inferred, not stated by the site). Unverified rows are self-reported. 8 of 142 rows have no CI half-width. The task count is not established: the accuracies do not share one denominator.

**For codescout:** The verified rows are the only fair harness comparison on this board; see [[2026-12-05-terminal-bench-2-0-same-model-spread-claude-code-ranks-last]].
