---
kind: entry
status: current
title: 'usage.db SQL recipes: corpus size, call mix, latency share (statistics R1, R2, R5)'
blind_spot: latency_ms excludes the write-lock wait, the recorder work and MCP transport. A run_command timeout and a non-zero exit are both success. A row exists only for a call that was made.
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-12-13 edited:run codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
needs: a usage.db; the 30-day retention sweep makes every count a floor
question: What does usage.db say about the mix, the errors and the latency of tool calls?
run: 'sqlite3 -readonly ./.codescout/usage.db  with the queries of the body (a path that starts with a dot is read as a dot-command by sqlite3 3.55: [[2026-12-13-sqlite3-3-55-reads-a-database-path-that-starts-with-a-dot-as]])'
source: docs/trackers/frictions/statistics.md:587 (recipes), :55 and :58 (blind spots)
status_since: 2026-11-22
verified_at: 'not run: copied 2026-11-23; the source says its recipes ran on 2026-11-11'
---

Copied from `docs/trackers/frictions/statistics.md`, section 13, which holds R1 to R13. Three are copied here; read the rest at the source. Run them read-only: `sqlite3 -readonly ./.codescout/usage.db` (the `./` is needed with sqlite3 3.55).

```sql
-- R1 corpus size and error rate (118278 rows, ids 180898-299175, 3928 errors)
SELECT COUNT(*), MIN(id), MAX(id), SUM(outcome<>'success') FROM tool_calls WHERE id<=299175;

-- R2 call mix
SELECT tool_name, COUNT(*) n, ROUND(100.0*COUNT(*)/(SELECT COUNT(*) FROM tool_calls WHERE id<=299175),2) share_pct
FROM tool_calls WHERE id<=299175 GROUP BY tool_name ORDER BY n DESC;

-- R5 share of summed latency by tool (run_command 785379 s, 98.0%)
SELECT tool_name, SUM(latency_ms)/1000 sum_s FROM tool_calls WHERE id<=299175 GROUP BY tool_name ORDER BY sum_s DESC;
```

Every recipe there is bounded by `id<=299175`, the snapshot of 2026-11-11. Drop the bound to ask about today; the figures in the comments then no longer match.

Blind spots, from section 2 of the same file (the `latency_ms` row, line 55, and the `outcome` row, line 58):

- `latency_ms` "excludes the cross-process write-lock wait, the recorder work after the call, the retention sweep, and MCP transport."
- `outcome` is `success`, `recoverable_error` or `error`. "A `run_command` timeout and a non-zero exit are both `success`."
