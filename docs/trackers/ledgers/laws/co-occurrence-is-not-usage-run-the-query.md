---
kind: entry
status: in-force
title: Co-Occurrence Is Not Usage — Run The Query
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

Greps return a plausible number rather than an error. Three that misled on 2026-08-28:
- Counting bare `---` for duplicate frontmatter gave 22 trackers, all false (session logs use `---` as an entry separator). Counting a frontmatter-only key (`kind:`) gave the true answer, 1.
- Filtering `doctor` output by an absolute project path matched nothing, reading like "clean". Response paths are relativized: project-internal ones are relative, only foreign repos stay absolute. Filter on the leading `/`.
- Ranking trackers by "documented query count": line-scoped grep said 0, file-scoped said 5 (mentions documenting a bug against a different tracker's id). Only executing the query separated "queries this" from "mentions both".

Rule: when a proxy and the real call disagree, the proxy measures co-occurrence. Run the thing. Anchor detection on structure (line-start, key prefix), never on a keyword.
