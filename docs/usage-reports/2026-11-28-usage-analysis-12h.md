# Usage Analysis — last 12 hours (2026-11-27 12:19 .. 2026-11-28 00:24 UTC)

Instruments: ad-hoc SQL over every `usage.db` (first pass), then the probes of `quality/probes`:
`scripts/friction-probe.py` (default and `--rows door`) and `probe-predicate-candidates.py`
(entry `2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps`).
Companion to `2026-11-28-usage-analysis.md` (window 2026-11-09 .. 2026-11-28).

## Method and checks

- The cutoff is the literal `2026-11-27 12:19:37` UTC, not `now`, so the window edge does not move between runs.
  The probes ran on `sqlite3 .backup` copies of the DBs with older rows deleted; the originals were not touched.
- 75 `usage.db` files exist. Five had calls in the window (codescout, extended-crawler, report-poc, claude-plugins, codex).
  The probes ran on the first four. `codex` had 4 calls.
- **Reconciliation.** SQL: 5,987 calls, 61 recoverable errors, 273 overflows (codescout). Probe: 6,016 calls, 61 errors, 274 overflows.
  The gap is the ~4 minutes between the two runs.
- **Positive controls.** `predicate-candidates` reported `calibration_projection_matches_sql` true five times; its naive `LIKE` control for
  zero-match greps over-counted by 49 rows (91 against 42).
- **Calibration of `friction-probe.py` against [[2026-08-15-tool-usage-investigation:TU-7]]** (`--calibrate`, full 30-day corpus): ratios 1.85, 1.79, 0.37, 0.55.
  The order of magnitude agrees. The order does not fully agree: `write_scope_denied` (n=21) and `il3_pipe_to_trimmer` swap places
  against [[2026-08-15-tool-usage-investigation:TU-7]]. Read the probe numbers as orders of magnitude.
- A first SQL pass imported CSV columns as text, so `overflow` and `max_ms` were wrong until a `CAST` fixed them. Numbers below use the corrected pass.

## Cross-project summary (MCP calls only)

MCP calls 7,057 | door calls 1,722 | sessions 63 | `error` 8 | `recoverable_error` 80 (1.1%) | overflow 312 (4.4%).

| project | MCP | door | error | rec | overflow | avg ms | sessions |
|---|---|---|---|---|---|---|---|
| codescout | 5,987 | 1,302 | 0 | 61 | 273 | 8,825 | 49 |
| extended-crawler | 485 | 201 | 8 | 5 | 21 | 2,889 | 4 |
| report-poc | 379 | 99 | 0 | 8 | 11 | 1,273 | 7 |
| claude-plugins | 202 | 120 | 0 | 6 | 7 | 963 | 11 |
| codex | 4 | 0 | 0 | 0 | 0 | 278 | 2 |

All 8 `error` rows are one cause: extended-crawler was activated read-only, so `edit_file` (5) and `create_file` (2) fail with
`File writes are disabled`. Why that project was read-only was not checked.

## Per tool (all projects)

| tool | calls | avg ms | max ms | overflow | ≥10 s |
|---|---|---|---|---|---|
| run_command | 3,165 | 17,075 | 831,094 | 198 | 394 |
| read_file | 1,474 | 16 | 327 | 0 | 0 |
| grep | 843 | 106 | 3,070 | 50 | 0 |
| edit_file | 714 | 59 | 2,612 | 0 | 0 |
| symbols | 382 | 678 | 21,011 | 52 | 3 |
| edit_code | 186 | 617 | 19,429 | 5 | 1 |
| create_file | 88 | 16 | 200 | 0 | 0 |
| memory | 67 | 205 | 2,494 | 0 | 0 |
| workspace | 37 | 114 | 612 | 0 | 0 |
| doc | 33 | 150 | 534 | 1 | 0 |

Also: `references` 14 calls (avg 10.7 s), `librarian` 14 (avg 11.3 s), `semantic_search` 9, `call_graph` 0.
`run_command` latency buckets: 1,313 under 100 ms, 1,053 under 1 s, 405 under 10 s, 394 at 10 s or more (14.5 h summed).
Door rows: `call:doc` 996, `call:box` 723 (23 errors), `call:py` 3. `doc` through MCP: 33 calls.

## Findings the probes added

1. **`run_command` failures recorded as `success`.** The SQL showed 0 errors. The probe reads the exit code (a floor: a background job that fails later is in no count):

   | project | failed commands | of recorded |
   |---|---|---|
   | codescout | 57 (2.3%) | 2,498 |
   | extended-crawler | 10 (3.2%) | 312 |
   | report-poc | 7 (2.7%) | 255 |
   | claude-plugins | 10 (9.2%) | 109 |

2. **Client mix.** In claude-plugins, 197 of 202 calls come from `codex-mcp-client`. In codescout, 758 of 6,016 (12.6%) do.
   Codex rows store no output, only result facts.
3. **Door, codescout (`--rows door`).** 872 calls (450 nested rows left out), 14 errors (1.6%). Refusals: `frictions/note` 4 of 11,
   `runtime/runtime/promote` 2 of 3, `-/find` 2 of 11. Failures: `call:doc/find` 2, `call:doc/merge_worktree` 1.
   412 of the 872 rows have no `cc_session_id` (hooks and test runs); `call:doc/find` has 397 calls, most likely from a hook (not verified).
4. **Friction over 12 hours is too small to read.** 61 errors, 58 runs, 3 runs of 2 or more (9.8% of errors). Immediate repeats:
   `replace_would_rename` 2 of 10, `edit_stale_match` 0 of 15.

## Friction over the whole retained corpus (30 days, 243,932 calls, 2.85% errors)

Immediate repeat after a guard message, the discriminator between a teaching guard and a blocking one:

| error family | n | immediate repeat |
|---|---|---|
| il1_read_overlaps_symbol | 1,073 | 25.1% |
| worktree_activate_required | 427 | 20.1% |
| unknown_enum_value | 109 | 14.7% |
| librarian_managed_artifact | 321 | 13.7% |
| missing_required_param | 248 | 6.5% |
| il2_structural_edit | 774 | 3.5% |
| il3_pipe_to_trimmer | 810 | 1.1% |

23.3% of errors sit in a run of 2 or more; the longest run is 10. An "immediate" repeat can be a sibling call from the same turn,
issued before the error existed; only a transcript separates the two (probe entry, 2026-11-23 measurement).

## Predicate candidates (codescout, 12 hours)

- `read_file` repeats: 60.8% of path-naming reads are repeats, 96.8% of those narrow (heading map, then section). Identical-argument
  repeats are 19–21 of 1,230 (1.5–1.7%). Do not quote the 60.8% headline.
- Zero-match `grep`: 5.9% (42 of 713 calls with output).
- Next call after an overflow: 36.9% switch tool, 32.5% query the buffer, 29.2% same tool with other arguments, 0.7% narrow.
  Own handle referenced at the next call: 31.0% (85 of 274); by session end: 40.9%. A mention in `read_output_ids`, not proof the content was needed.
- Bigrams: `run_command` → `run_command` 27.2% of adjacent pairs; `read_file` → `read_file` 10.8%.

## Corrections to the first pass

- "`run_command` has 0 errors" was misleading: see finding 1.
- The earlier comparison (1.1% now against 2.7% for 2026-11-09 .. 2026-11-28) compares a night window with a 20-day window and shows no trend.

## Not covered

- Native harness tools (`Read`, `Grep`, `Bash`) are not in `usage.db`. The probe entry for them
  (`what-did-agents-do-with-native-read-grep-glob-write-edit-and`) was not run.
- Projects with no calls in the window were not probed. The step-7 session drill-down was not done.
- Raw probe output of the run: `fp12-codescout.txt`, `fp12-door.txt`, `pc12.txt` in the session scratchpad (not kept in the repository).
