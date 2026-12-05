---
kind: entry
status: live
title: 'Terminal-Bench is versioned like software: 2.0, 2.1, 3.0, 4.0, 4.1, each with its own board'
benchmark: Terminal-Bench 2.0-4.1
created: 2026-12-05
entry_kind: benchmark
evidence: primary
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://www.tbench.ai/news
status_since: 2026-12-05
---

**Valid:** dated 2026-12-05

**Claim:** The Terminal-Bench team maintains the benchmark as software ("Benchmarks are software and should be maintained like software"). A new version fixes or replaces tasks, and each version has its own board. No post read on 2026-12-05 says that an old board is closed; the old boards simply stop getting rows once a newer version exists.

**Numbers (dates from the tbench.ai news list; board facts from the read endpoint):**

| Version | Post date | Why | Board on 2026-12-05 |
|---|---|---|---|
| 2.0 | 2025-11-07 | "A harder, better Terminal-Bench" with Harbor; 89 tasks | 142 rows, 73 verified, all copied to the Harbor hub on 2026-08-28; none since |
| 2.1 | 2026-05-06 | fixes 28 of the 89 tasks: 9 with changed external dependencies, 8 with too-small resource budgets, misspecified tests; "no task is unsolved in Terminal-Bench 2.1" | 22 rows, created 2026-07-08 to 2026-09-03 |
| 3.0 | 2026-07-30 | new tasks "at the frontier" | 12 rows, 2026-08-12 to 2026-08-19 |
| 4.0 | 2026-08-28 | calibrated time, CPU and memory; flat 8-hour agent timeout; removed 8 tasks (2 saturated: solved 5/5 by every class of the latest models); fixed 19; semantic versioning, so a breaking change means a new major version | 57 rows, 2026-08-27 to 2026-11-18 |
| 4.1 | 2026-11-09 | hardened verifiers against reward hacking (agent code runs as an untrusted user); 162 of 11,550 trials changed score; all 35 agents stay inside their old 95 % CI; 4.0 runs were rescored from stored artifacts at $0 extra inference | 70 rows, the site default, still growing |

- Integrity rules (post "Leaderboard Integrity Update", 2026-04-19): ATIF trajectories are required for all passing trials; an agent judge reviews passing trials; reward hacking scores 0; cheating takes a submission down. Two harnesses were removed for cheating (OB-1 changed timeouts and shipped encrypted solutions; Pilot uploaded the `tests/` folders); ForgeCode trials that fetched solutions from the internet were rescored to 0.
- The 2.0 audit paper (Buchanan, Zhou, Linderman, Ré, arXiv 2611.08417, 2026-11-05) found issues in roughly 30 % of the benchmark; the repairs raised accuracy by over 10 pp; ranks moved by up to three places (Spearman rho 0.958).
- Next: a v5.0 milestone with "more involved task developments". Minor versions do not change the agent-facing environments.

**How to refresh:** the board list is in the site's JavaScript (`HOME_BENCHMARKS`): 2.0 is package `terminal-bench/terminal-bench-2`, board `2-0`; 2.1 is `terminal-bench/terminal-bench-2-1`, board `main`; 3.0, 4.0 and 4.1 are `terminal-bench/terminal-bench`, boards `3-0-0`, `4-0-0`, `4-1-0`. POST `{"package":..,"name":..}` to `https://ofhuhcpkvzjlejydnvyd.supabase.co/functions/v1/leaderboard-read`.

**Caveats:** No page read defines the `verified` flag of the 2.0 board; the boards of 2.1 and later carry no such flag. The 4.0 post gives no total task count.

**For codescout:** A Terminal-Bench number is only comparable within one version. Cite the version with each number. A 2.0 result can be off by more than 10 pp because of broken tasks.
