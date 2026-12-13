---
kind: entry
status: open
title: 'The 8 s workspace/symbol budget fix of 95e240ad522e54b8 leaves the first call after a 300 s gap or a new process paying it: 69% and 53% of those calls against 18%'
created: 2026-12-13
direction: code-mode
entry_kind: measurement
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: session 38ed83f7, 2026-12-13, symbols investigation
status_since: 2026-12-13
---

**What is open:** [[95e240ad522e54b8]] (fixed 2026-10-30) gave a language whose `workspace/symbol` used the full 8 s `PER_LANG_BUDGET` a 1.5 s `SHORT_LANG_BUDGET` for `LANG_TIMEOUT_MEMORY` (300 s), in the static `LSP_LEG_HEALTH` of the codescout process (`src/tools/symbol/symbols.rs:998-1073`). Its own `unverified` line: "The 5 min memory window and 1.5 s short budget are chosen, not derived. The first call after a server start still pays the full 8 s when the server does not answer." This entry measures that.

**Measurement (2026-12-13):** `.codescout/usage.db` read-only, client `claude-code`, 30 days to 2026-12-13 12:22 UTC, `symbols` name searches with no `path` (the project-wide branch), a call counted as paying the budget when `latency_ms` is in [7900, 9500):

| call | n | at the 8 s budget |
|---|---:|---:|
| first of its Claude Code session | 221 | 118 (53%) |
| within 300 s of the session's previous one | 444 | 79 (18%) |
| more than 300 s after the session's previous one | 292 | 202 (69%) |

By ten-day period the share fell: 47% (2026-11-11..20, n 375), 41% (..30, n 401), 35% (2026-12-01..10, n 173), 0% (2026-12-11..13, n 9, too few to read).

**Live, 2026-12-13 12:21-12:22 UTC, instance 4ff5:** every server answered `workspace/symbol` within 100 ms but one, which answered `[]` after 2.7 s and, a minute later, after 0.67 s; rust-analyzer answered with the match. The tree-sitter pass then took about 0.4 s. No budget-exceeded warning in the log. Which server was slow is not known: the `lsp response` line of `request_with_timeout` (`src/lsp/client.rs:1113-1174`) names no language, and `html` and `css` answer `-32601 Unhandled method workspace/symbol` on every call.

**Blind spots:** a session is not a process (a codescout restart inside a session empties the memory and is counted as "within 300 s"); the [7900, 9500) window is a proxy for a budget timeout, not its log line.

**Next:** (1) put the language in the `request_with_timeout` span, so a slow leg names its server; (2) with that, decide whether the memory should outlive 300 s or the process (the servers are shared per workspace, the memory is not); (3) stop asking `workspace/symbol` of a server that answered `-32601` once.

## Now

Step 1 done in c20edbc9c (gate green): each `workspace/symbol` leg of a project-wide search logs, at debug, `workspace/symbol leg` with `language`, `elapsed_ms`, `budget_ms` and `outcome`. Next: after a release and `/mcp`, run a few no-path `symbols` searches, read the leg lines in the instance's `.codescout/debug.log*` and name the slow server; then decide steps 2 and 3.
