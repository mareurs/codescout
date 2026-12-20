---
kind: entry
status: superseded
title: 'Project 2, step 6: an action leaves the MCP list when it had at most 3 calls in 14 days from root sessions that did not build the path'
anchors:
- src/librarian/advertised.rs sha256:aa489bdbd101bfc4620cd12978ff0cc7587a1fb80a0827dbbf71de63be36eb14
closed: 2026-12-20
created: 2026-11-21
entry_kind: decision
log:
- '2026-11-21 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-22 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-20 open -> superseded codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: 'operator, 2026-11-21, session 305b2f32: answer ''ok'' to the group B proposal of the residuals stream'
status_since: 2026-12-20
when: next
---

**Decision (operator, 2026-11-21, reversible):** the rule of step 6 of [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]] is the rule of step 2, with the two corrections of [[2026-11-18-the-project-2-usage-baseline-counts-the-sessions-that-built]].

**The rule.** An action leaves the advertised MCP list when it had at most 3 calls in 14 days. A call counts when it came through MCP (`tool_name` `doc`) or through the door (`call:doc`), from a root session (a subagent counts under its root). Two corrections to the old baseline: the window starts on the first day the path existed, and the rate is compared per day; the sessions that built the path and the session that measures are left out.

**The instrument.** `codescout box residuals measure-usage --since <first day of the path> --exclude-session <root id>...` (added with this decision; the entry names the excluded sessions and the rows it removed, and gives the rate per day). Builder root sessions known on 2026-11-21: `305b2f32-c048-42f9-a16d-0fdd4ef56073`, `9ba5c9a4-0aa8-42a4-9b85-cb26912f6230` and `65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2`. A later session that changes the door or the runner is added to the list when it is measured.

**A fact the entry of 2026-11-18 does not record.** `[librarian] doc_over_mcp = false` in `.codescout/project.toml` (commit `744c9a513`, 2026-11-20) takes the whole `doc` tool out of the MCP list of this project, not only the nine actions of step 2. In `usage.db` the `doc` rows through MCP were 181 on 2026-11-20 and 0 on 2026-11-21 (a partial day), and the `call:doc` rows were 61 and 4 (read with `sqlite3` on 2026-11-21). So for a session that started after the change, only the door arm exists. The measure of step 2 (failed calls per hidden action, due 2026-12-03) has the same limit: read the MCP arm only for the window before the change.

**First reading, not a basis yet.** A dry run on 2026-11-21 06:34Z (window from 2026-11-17, 4.3 days, the three builder sessions excluded, 12487 rows removed): `doc` through MCP 949 calls from 21 root sessions (222 per day); through the door 45 calls from 3 root sessions (10.5 per day, 5 failed); `codescout py` 2 runs from 1 root session. The window is short, and the MCP arm ends on 2026-11-20 for the reason above.

**What it does not decide:** which actions leave in step 6. That follows from the measurement at day 14.

**Revisit when:** the measurement of 2026-12-03 has run, or the door arm stays too small to rank the actions.

**Rests on:** [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]].

## Reaffirmed

2026-11-27: 2026-11-28: checked at the bytes. The rule holds and no step 6 removal has been made: DOC_HIDDEN in src/librarian/advertised.rs still holds the eight actions of step 2. The measurement of 2026-12-03 has not run. Since 2026-11-21 graft left the callable schema as well (37002c66c), so it cannot be a step 6 candidate; doc_over_mcp = false is still set in .codescout/project.toml.

## Closed

**Superseded by:** [[2026-12-20-doc-and-librarian-are-door-only-in-every-project-the-staged]]
