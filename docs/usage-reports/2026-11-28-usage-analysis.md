# Usage Analysis — 2026-11-28 (window 2026-11-09 .. 2026-11-28, compared with 2026-11-08 report)

Scope: 75 `usage.db` files found (`find ~/work -maxdepth 5`; an unbounded `find ~/work` timed out at 60 s).
Only the six busiest were queried for the window: codescout, MRV-poc, claude-plugins, backend-kotlin,
ie-pal-engine, eduplanner-ui. Per-tool detail is for the codescout DB only.
The recorder keeps ~30 days, so the DB spans 2026-10-29 .. 2026-11-28; no rename fold was needed.
`outcome` has three values: `success`, `recoverable_error`, `error`. Counting only `error` hides the real rate.
Not run: `friction-probe.py` (commands that fail but record `success`) and the step-7 session drill-down.

## Cross-project summary (since 2026-11-09, MCP calls only)

| project | calls | error | recoverable | rec % | overflow | avg ms |
|---|---|---|---|---|---|---|
| claude/codescout | 187,422 | 135 | 5,002 | 2.7 | 12,287 | 5,834 |
| southpole/MRV-poc | 26,326 | 25 | 632 | 2.4 | 1,473 | 999 |
| claude/claude-plugins | 19,553 | 22 | 614 | 3.1 | 957 | 1,482 |
| invest-europe/ie-pal-engine | 13,100 | 10 | 252 | 1.9 | 889 | 2,353 |
| mirela/backend-kotlin | 9,633 | 6 | 254 | 2.6 | 533 | 1,339 |
| mirela/eduplanner-ui | 2,434 | 0 | 91 | 3.7 | 105 | 1,120 |

The door (`codescout call`) wrote 17,909 rows in the codescout DB over the whole DB span:
`call:doc` 12,198 (2 errors), `call:box` 5,619 (286 errors), `call:py` 92 (9 errors). They are not in the table above.

## codescout vs the 2026-11-08 report

| measure | 11-08 report (14 d) | now (20 d) |
|---|---|---|
| calls / day | ~4,400 | ~9,400 |
| recoverable rate | 3.2% | 2.7% (1.0% on 11-27) |
| `error` rows | 28 | 135 (0.07%) |
| overflow rate | 5.7% | 6.6% |
| `run_command` recoverable rate | 2.0% | 1.4% |
| `edit_file` recoverable rate | 8.0% | 8.6% |

Daily recoverable rate: 1.8–4.2% from 11-09 to 11-26, then 1.0% on 11-27. Peak volume 17,428 calls on 11-22.

## codescout — per tool since 2026-11-09

| tool | calls | avg ms | err | rec | rec % | ovf |
|---|---|---|---|---|---|---|
| run_command | 70,663 | 15,168 | 0 | 1,010 | 1.4 | 7,716 |
| read_file | 38,057 | 5 | 0 | 1,528 | 4.0 | 0 |
| grep | 27,933 | 142 | 0 | 105 | 0.4 | 2,381 |
| edit_file | 16,390 | 39 | 41 | 1,408 | 8.6 | 0 |
| symbols | 15,403 | 549 | 1 | 77 | 0.5 | 1,721 |
| edit_code | 6,628 | 302 | 29 | 419 | 6.3 | 45 |
| doc | 5,180 | 114 | 5 | 211 | 4.1 | 294 |
| create_file | 3,797 | 23 | 44 | 145 | 3.8 | 0 |
| workspace | 1,028 | 202 | 0 | 8 | 0.8 | 25 |
| memory | 879 | 138 | 0 | 37 | 4.2 | 2 |
| references | 398 | 6,211 | 0 | 26 | 6.5 | 4 |
| get_guide | 348 | 5 | 0 | 5 | 1.4 | 0 |
| tree | 261 | 65 | 0 | 7 | 2.7 | 10 |
| librarian | 157 | 8,784 | 0 | 6 | 3.8 | 83 |
| call_graph | 109 | 13,116 | 6 | 1 | 0.9 | 0 |
| semantic_search | 107 | 568 | 0 | 8 | 7.5 | 6 |

`semantic_search` has 107 calls against 27,933 `grep` calls. `symbol_at`: 4 calls.

## Recoverable-error families since 2026-11-09 (codescout)

Counts are the top distinct message prefixes (first 90 characters), so a family can be larger than its listed rows.

| n (listed rows) | tool | family |
|---|---|---|
| ≥586 | edit_file | structural edit refused (`fn ` 337+75+57+25, `def ` 42, `struct ` 35, `enum ` 15) — was 99 in the 11-08 report |
| ≥332 | edit_file / create_file / doc / edit_code | `Write blocked: git worktrees detected but workspace(action='activate') has not been called` (188+74+39+31) — was 84 |
| ≥76 | grep | `output_mode` is not a grep parameter (33+22+21) — was 21 |
| ≥108 | run_command | shell access to source files blocked (64+29+15) — was 220 |
| 36 | edit_file | `edits` passed as a string that is not valid JSON |
| 27 | create_file | file already exists (scratchpad path) |
| 25 | read_file | `end_line` without `start_line` |
| 33+ | read_file | librarian-managed artifact (`issue-clusters.md` 18, `artifact-identity-session-log.md` 15) |
| 39 | read_file | range overlaps a named symbol (`tests` 21, `call` 18) |
| 15 | run_command | IL3 violation: piped `git commit -F …` |

Hard `error` rows over the whole DB span: `create_file` 30, `edit_file` 26, `edit_code` 8, `approve_write` 4 — "File writes are disabled:
the active project … was activated read-only" (and the same text for two `.worktrees/` roots). `call_graph` timed out after 60 s 6 times.
Door errors: `call:box` exit 2 — `--text` needs a field and a source (11 + 7 for `--text body -`), live entry already has this title (9),
pathspec commit refused (10), anchor file differs from HEAD (8), `find` without text (5).

## Slow run_command (>10 s) since 2026-11-09

Classes are a substring match on the command, so they overlap and are approximate. Hours are summed per call, so parallel sessions add up.

| class | n | hours | avg s |
|---|---|---|---|
| cargo | 7,118 | 236.3 | 120 |
| other | 1,129 | 16.3 | 52 |
| python | 695 | 15.8 | 82 |
| sleep/wait | 313 | 13.0 | 150 |
| gate.sh | 60 | 6.4 | 385 |
| docker | 6 | 0.1 | 39 |

The 11-08 report had 464 slow cargo calls (12.2 h) in 14 days. Now it is 7,118 (236 h) in 20 days.
The top slow cargo commands are `scripts/with-slot.sh cargo clippy …` (13 sessions, two variants, 88 and 86 calls) and
`cargo test` in the worktrees `e4a-derived-read-20261117` (133), `tracker-migration` (139), `c3-vector-cache-20261114` (67).
Daily slow-cargo hours: 5–15 h until 11-21, then 27.9 h (11-22), 28.0 h (11-24), 20.4 h (11-27).

`run_command` latency, non-error calls: 31,414 under 100 ms, 22,081 under 1 s, 7,848 under 10 s, 9,321 at 10 s or more (13%).

## LSP since 2026-11-09

- Slowest handshakes: java 2.5–2.7 s avg (max 8.0 s; 602 `new_session`, 90 `idle_evicted`), kotlin 0.7 s avg (max 7.4 s; 763 `new_session`).
- Failed starts: java `LSP server disconnected` ×3 (last 2026-11-21); kotlin `mux process failed to start` on 2026-11-13 (≥9 rows, one per start).
  The 11-08 report had java ×21, rust lock ×19, kotlin ×~40. No rust lock failure appears in the rows read here (output limited to 10 rows).

## Findings, in order

1. The cargo wait time grew about 20× in total hours, tied to leased gate slots and worktrees. It is not a codescout tool cost.
2. `edit_file` structural-edit refusals grew from 99 to at least 586, and the `edit_file` recoverable rate is the highest of any tool (8.6%).
3. The worktree "activate first" block grew from 84 to at least 332 rows across four tools.
4. `grep` with `output_mode` grew from 21 to at least 76 rows: agents still guess the native name.
5. `semantic_search` is nearly unused (107 calls); `call_graph` and `references` are slow (13 s and 6 s avg) and `call_graph` timed out 6 times.
6. Improved: `run_command` shell-on-source refusals and the overall recoverable rate.

## Update, same day (after the 12 h measurement)

The 12 h report (`2026-11-28-usage-analysis-12h.md`) shows that findings 2 and 3 describe old code. Commits `f4d04ddac`, `8cd438132` and `99c43a10b` removed the guards behind them on 2026-11-26 and 2026-11-27, and no row follows those commits. Read the counts of findings 2 and 3 as history, not as a trend ("growing").

The 25 `end_line` without `start_line` refusals (case [[test-escape-hardening:I-6]] of the 2026-05-27 report) are fixed on `experiments` by `e5ca4843d`. The repair is silent, as for `offset` and `limit`. The measure after one week is the residual `2026-11-28-measure-read-file-end-line-alone-refusals-one-week-after-the` (`revisit_by` 2026-12-05).
