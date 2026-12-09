---
kind: entry
status: live
title: 'Terminal-Bench 4.1 board: 70 rows, no verified flag, each model in one harness only'
benchmark: Terminal-Bench 4.1
created: 2026-12-05
entry_kind: benchmark
evidence: primary
harnesses:
- Claude Code
- Codex
- Antigravity CLI
- GitHub Copilot
- Grok Build
- Muse Code
- mini-swe-agent
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/leaderboard/terminal-bench/2.0
status_since: 2026-12-05
---

**Valid:** dated 2026-12-05

**Claim:** Terminal-Bench 4.1 is the site's default board (made 2026-11-03, updated 2026-12-05). Its rows have no `verified` field, and its schema does not ask for one. No model appears under two harnesses, so the board cannot show a harness effect. It does show reasoning-effort sweeps and cost.

**Numbers (accuracy ± CI half-width, 330 trials per row, with total cost):**

| Rank | Harness | Model | Effort | Accuracy | Cost |
|---|---|---|---|---|---|
| 1 | GitHub Copilot | Copilot Fusion | max | 71.21 ± 2.9 | $1,987 |
| 2 | Claude Code | Opus 5.5 | max | 65.76 ± 3.1 | $4,719 |
| 2 | Claude Code | Fable 5.2 | max | 65.76 ± 2.9 | $16,493 |
| 4 | Antigravity CLI | Gemini 4 Carbon | high | 64.55 ± 3.2 | $1,358 |
| 5 | Claude Code | Sonnet 5.5 | max | 63.94 ± 3.0 | $7,334 |
| 6 | Codex | GPT-6.2 Astra | max | 62.12 ± 2.3 | $1,409 |
| 7 | Codex | GPT-6.2 Sol | max | 61.52 ± 2.8 | $349 |

- Rows per harness: Claude Code 29, Codex 15, mini-swe-agent 14 (two spellings), Antigravity CLI 5, Grok Build 3, Muse Code 3, GitHub Copilot 1.
- Claude Code is the harness for most third-party models on this board: Kimi K3.1 Pro (59.7), GLM 5.4 (44.2), DeepSeek V4.1 Flash (38.5), Mistral Large 4 (27.6), Qwen3.8-Max (27.0) and others.
- Effort sweeps in one harness: Opus 5 in Claude Code goes from 34.9 (low) to 53.3 (xhigh), 18.5 pp; GPT-6 Astra in Codex from 50.9 (low) to 60.3 (max), 9.4 pp. Max effort is not always the best row: Opus 5 scores 52.1 at max against 53.3 at xhigh.
- Cost per row differs by large factors at similar accuracy: Fable 5.2 and Opus 5.5 tie at 65.76, at $16,493 and $4,719.

**How to refresh:** `curl -s -X POST -H 'Content-Type: application/json' -d '{"package":"terminal-bench/terminal-bench","name":"4-1-0"}' https://ofhuhcpkvzjlejydnvyd.supabase.co/functions/v1/leaderboard-read`. The snapshot of 2026-12-05 is attached as `tb41.json`.

**Caveats:** No row is marked verified, so the board does not say who checked a row. Every row has a CI half-width.

**For codescout:** Claude Code is the de facto harness for open models on this board. A codescout result in Claude Code therefore says something about many models, not only Claude.
