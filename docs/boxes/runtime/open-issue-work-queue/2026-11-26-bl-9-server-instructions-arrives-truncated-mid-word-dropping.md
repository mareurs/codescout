---
kind: entry
status: done-archived
title: 'BL-9: server_instructions arrives truncated mid-word, dropping the guide pointers'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-9
**Task:** server_instructions arrives truncated mid-word, dropping the guide pointers
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-15-server-instructions-truncated-before-reaching-the-model]]
**Next:** Done, archived. MEASURED the client limit at 2048 CHARACTERS (2^11) from a live session's own cut point — byte 2092 / char 2048, mid-token. Found three defects where the filing named one: cap 2200 was ABOVE the cliff; it was named CHARS but compared against String::len() = BYTES (2127 vs 2081 on this surface); and the test measured build_server_instructions(None) while production passes Some(&status) — 2127 green vs 2350 shipped. build_server_instructions now GUARANTEES the fit: static slice never sacrificed, dynamic block trimmed at a line boundary with an announced note. Static cut 2081 -> ~1880. Blocks that cannot fit at any ordering split to [[2026-11-26-bl-37-kotlin-warnings-workspace-table-and-custom:BL-37]].

### BL-9 — server_instructions arrives truncated mid-word, dropping the guide pointers
**done**
