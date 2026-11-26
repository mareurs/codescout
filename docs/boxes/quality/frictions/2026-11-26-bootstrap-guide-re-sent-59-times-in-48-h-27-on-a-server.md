---
kind: entry
status: inbox
title: 'Bootstrap guide re-sent 59 times in 48 h: 27 on a server restart and 14 on a return to the home root'
tags:
- guide-ledger
- token-economy
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: med
status_since: 2026-11-26
tool: workspace
---

Measured in the usage database (tool_calls.deliveries_json, engine session-opener), 48 h, 30 sessions.

Deliveries of the bootstrap guide: 101. 42 are the first one of a session. 59 are re-sends: project_switch 53 (102 KB), activate 3, post_compact 2, idle_ttl 1. Only the 2 post_compact re-sends are certainly needed (the compaction dropped the text).

The 53 project_switch re-sends split two ways:
- 27 come on the first call of a NEW server process. Cause: server construction re-arms PROJECT_SCOPED whenever the loaded ledger is non-empty (server.rs, "a prior server already served this conversation"). A reconnect (/mcp, a release build) keeps the model's context, so the re-send repeats text the model holds. The code comment accepts this as "one re-send"; one session paid it 28 times.
- 26 come on a workspace(activate) call on the SAME process. 14 of those return to the session's own first project root (the model already holds the guide for it); 12 go to a foreign root.

Window check (usage.db started_at, UTC, no change to the re-arm code in git in that window): the last 24 h alone show 62 opener deliveries, 20 project_switch, of which 17 are the first call of a new server process and 3 are a same-process workspace call. The 26 same-process ones in 48 h are concentrated in one older build (28 switches of one session on 2026-11-24/25). So the restart re-arm is the current dominant cause.

Also seen: a hook run by hand inside run_command with a fake session_id (a measurement script) re-keyed the live server's session (cc_session_id became "x") and re-armed every guide. Not a product bug, a trap: the hook publishes the rendezvous for its parent server.

Not decided: whether to persist the last root in the ledger (the plan's Ruling 2 refused a third on-disk shape), or to skip the re-arm when the activated root is one the session already activated. Both texts delivered were byte-identical within a variant (2 sha256 variants, 56 and 47 deliveries).
