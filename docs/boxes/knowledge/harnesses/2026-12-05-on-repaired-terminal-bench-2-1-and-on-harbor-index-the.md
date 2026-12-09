---
kind: entry
status: live
title: On repaired Terminal-Bench 2.1 and on Harbor-Index, the vendor harness beats Terminus 2 for most models
benchmark: Terminal-Bench 2.1, Harbor-Index 1.0
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- Codex
- Gemini CLI
- Terminus 2
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/news/terminal-bench-2-1
status_since: 2026-12-05
---

**Valid:** dated 2026-12-05

**Claim:** The 2.0 result "Claude Code is last among verified harnesses" does not hold on the repaired 2.1 tasks. With Terminus 2 as the common control harness, Claude Code and Codex score higher than Terminus 2 for the same model, and Gemini CLI scores lower or equal.

**Numbers (Terminal-Bench 2.1 board, accuracy ± CI half-width, effort in brackets; no row is marked verified):**

| Model | Vendor harness | Terminus 2 | Gap |
|---|---|---|---|
| Opus 4.7 | Claude Code 68.9 ± 2.8 (max) | 66.1 ± 2.7 (max) | +2.8 |
| Fable 5 | Claude Code 83.8 ± 2.3 (xhigh) | 80.5 ± 2.3 (high) | +3.3, efforts differ |
| GPT-5.5 | Codex 83.2 ± 2.2 (xhigh) | 78.0 ± 2.4 (xhigh) | +5.2 |
| Gemini 3 Pro | Gemini CLI 65.8 ± 2.7 (high) | 73.9 ± 2.5 (high) | -8.1 |
| Gemini 3.1 Pro | Gemini CLI 65.8 ± 3.3 (high) | 65.6 ± 3.2 (high) | +0.2 |

- The 2.1 post: Claude Code with Opus 4.6 rose from 58.0 % on 2.0 to 70.1 % on 2.1, "the largest gain" of the pairs shown; Codex CLI with GPT-5.3-Codex rose from 73.3 % to 79.1 %. So the task repairs moved Claude Code more than the other harnesses.
- Harbor-Index 1.0 (https://www.tbench.ai/news/harbor-index): 82 hard tasks drawn from 29 benchmarks. Native harness against Terminus 2 on a paired subset: GPT-5.5 24.7 % against 21.2 %, Gemini 12.2 % against 7.3 %. Over six open models, Claude Code solved 28 tasks and Terminus 2 solved 26. Open models in Claude Code had a low cache-hit rate, which raised their cost and put them off the cost Pareto frontier. The top pair is GPT-5.5 in Codex CLI at 25.6 %; no pair clears 30 %.

**Caveats:** Every gap is one or two CI half-widths, so each one alone may be noise. Fable 5 compares different efforts. The 2.1 board has no verified flag. The Harbor-Index Gemini line does not name the Gemini version.

**For codescout:** A harness ranking can flip with a task repair, so judge a harness on a repaired, versioned task set. The low cache-hit rate of open models in Claude Code is a cost risk for any codescout eval that runs open models through Claude Code.
