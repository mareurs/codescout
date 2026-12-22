---
kind: entry
status: inbox
title: box writes hang for minutes (edit --status, frictions note) while a box merge-dev of another project runs
created: 2026-12-22
entry_kind: friction
friction_kind: other
log:
- '2026-12-22 inbox created codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
session: f8aaf596-abf8-4804-9e1e-3611adbc35cc
severity: low
status_since: 2026-12-22
tool: box
---

**What happened (2026-12-22, codescout checkout, branch experiments):** `codescout box quality/frictions edit <key> --status fixed-verified` printed nothing for 15 min until an outer `timeout 900` killed it; the status was unchanged. A first try had run past 30 s. The same day `codescout box frictions note --title ... --tool box` outlived a 30 s tool limit and, started again in background, ran 10 min; both calls wrote an entry (a duplicate). Earlier the same session, `box edit --old/--new` once took 6 min.

**Seen alongside, not proven as the cause:** during every hang a `codescout box merge-dev ... --gate uv sync ... pytest` of another project (MRV-poc) was running; after it ended, no such process was left. The last log line of the stuck edit was `derived index refreshed refresh_ms=30755`.

**Cost:** one status change had to be written by hand into the entry's frontmatter; a box write cannot be trusted to return inside a tool limit.

**Worth checking:** whether box writes wait on a lock or index refresh that a merge-dev of an unrelated project holds, and whether they can say so instead of staying silent.
