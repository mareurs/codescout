---
kind: entry
status: current
title: 'usage.db error-family queries: population, per-session repeat, recovery'
blind_spot: 'The outcome vocabulary decides every filter: the audit names success and error, and statistics.md lists a third value, recoverable_error. Check SELECT DISTINCT outcome first.'
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: a usage.db with the err_family column
question: Which error families occur, how often do sessions repeat them, and what does the next call do after one?
run: sqlite3 -readonly .codescout/usage.db  with the queries of the body
source: docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md:396
status_since: 2026-11-22
verified_at: 'not run: copied 2026-11-23; the source dates the audit 2026-08-16'
---

Copied from `docs/trackers/archive/2026-08-16-iron-law-gate-firing-audit.md`, "Method — how to repeat this" (line 396). The audit ran on the `usage.db` of that day; the column names are those of `tool_calls`.

```sql
-- population
SELECT err_family, COUNT(*) FROM tool_calls
WHERE outcome='error' GROUP BY err_family ORDER BY 2 DESC;

-- per-session repeat (the learning axis)
SELECT err_family, COUNT(*) sessions,
       SUM(CASE WHEN n=1 THEN 1 ELSE 0 END) once_only,
       SUM(CASE WHEN n>=2 THEN 1 ELSE 0 END) repeated, MAX(n) worst
FROM (SELECT err_family, session_id, COUNT(*) n FROM tool_calls
      WHERE err_family LIKE 'il%' AND session_id IS NOT NULL
      GROUP BY err_family, session_id)
GROUP BY err_family;

-- recovery (the TU-7 axis)
SELECT n.tool_name, COUNT(*), SUM(n.outcome='success'), SUM(n.err_family LIKE 'il3%')
FROM tool_calls r JOIN tool_calls n
  ON n.id=(SELECT MIN(x.id) FROM tool_calls x
           WHERE x.session_id=r.session_id AND x.id>r.id)
WHERE r.err_family='il3_pipe_to_trimmer' GROUP BY n.tool_name;
```

The trap the source names: `outcome` values are `success` and `error`, not `ok`. "A filter of `outcome!='ok'` matches every row and silently reports successes as errors." Run `SELECT DISTINCT outcome FROM tool_calls` before filtering. The statistics file lists a third value, `recoverable_error`, so the vocabulary has changed since the audit.
