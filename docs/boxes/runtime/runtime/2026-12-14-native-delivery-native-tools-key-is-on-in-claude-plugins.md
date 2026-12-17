---
kind: entry
status: open
title: 'native-delivery: native_tools key is on in claude-plugins; first four native:Read rows are 24-28 ms; telemetry check'
created: 2026-12-14
entry_kind: note
log:
- '2026-12-14 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-14
topics:
- native-delivery
---

2026-12-14 ~19:06 UTC: the operator turned the key on. The file /home/marius/work/claude/claude-plugins/.claude/codescout-companion.json holds {"native_tools": true} (git-ignored there, .gitignore:30); deleting the file turns it off. It is the main checkout of claude-plugins, a separate repository: its rows go to that repository's usage.db, not to the codescout root that s2_live_measure.py reads. Which root the S2 ruling reads is still open ([[2026-12-14-native-delivery-phase-2-release-a-rulings-and-deferred]]).

Release A is installed as codescout-companion 1.26.23 in all six profiles (a peer session ran the release; register.ts in each cache holds native_tools). No git tag contains c9176122.

Probe at 19:23 UTC: one headless `claude -p` session (profile .claude-stef, cwd claude-plugins, tool Read only) read four files. Rows 112894-112897 of claude-plugins/.codescout/usage.db: native:Read, 27/24/26/28 ms, success; row 112897 carried an anchored-entries delivery, the other three had none (no entry anchored to those files). The native path runs unredirected and delivers. Four rows from one short session are not a working day: precondition (i) of D7 (p50/p95 of latency_ms of native: rows after a working day, threshold about 150 ms) is still open. The earlier codescout rows were 86-171 ms; the cause of the gap is not checked.

Telemetry check (operator asked: do we lose statistics?). Verified in code and in the database:
- A native call writes one native:<Tool> row only when the project already has a usage.db, and nothing for a file outside any git repository (door.rs record_native). Edit and Write rows exist (tests at.rs) but the hook path was probed for Read only.
- The guard writes no row and no log line when it refuses or exempts: pre-tool.mjs has no logging, and codescout-companion.log is written only by box-flush-stop and goal-stop-hook. So a refusal that no longer happens leaves no gap in a counter.
- query_stats and the tool-usage resource keep native: rows apart from MCP tools (db.rs:1976, tool_usage.rs:156).
- Real change: in a session with the key on, a Read/Edit/Write that used to be redirected into read_file/edit_file/edit_code/create_file now appears as native:<Tool>. Any query that counts tool_name in ('read_file','edit_file','edit_code','create_file',...) sees fewer rows for those sessions (examples: recipes cap17-count.py, cap17-shell.py). s2_live_measure.py has EDIT = {edit_code, edit_file, create_file} and would miss native:Edit and native:Write: this is the Release B item, harmless today because the key is not on in the codescout root.
- Not checked: external consumer, radar, Langfuse and session-bridge consumers; the second-order effect of native rows on pair counts of ledgers.
