---
kind: entry
status: fixed-verified
title: buddy SessionStart on compact takes prev_sid from a last-writer pointer, so it names a peer session although the session id does not change on compact
tags:
- buddy
- compaction
- session-id
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: med
status_since: 2026-11-28
tool: SessionStart:compact hook
---

**What happened:** On compact the session id is unchanged: all 2,894 rows of session e3d5a776 carry that sid before and after the boundary. The buddy hook still reports `from=<prev>` with another sid (4d587796), a concurrent peer session. `.buddy/.session-start-trace.log` shows the same shape: a compact line with `sid=4d587796 prev=71d13fb6`, again a peer.

**Cause (by code reading, claude-plugins/buddy/scripts/hook_helpers.py handle_session_start, about lines 334-350):** prev_sid comes from the env `BUDDY_PREV_SID`, which hook_entry.py reads from `.buddy/.current_session_id` before it overwrites it. That file is last-writer across all sessions of the repository.

**Effects:**
- Observed: the `from=` marker and the `parent_sid` field of `.buddy/<sid>/state.json` hold a peer sid (state.json of e3d5a776 says parent 4d587796).
- Reproduced in a controlled test (buddy handle_session_start in an empty temp project, BUDDY_PREV_SID naming a peer): session A held architecture-snow-lion, peer P held debugging-yeti and prompt-hamsa. On source=compact for A the dismissal notice said "released: debugging-yeti, prompt-hamsa", A's own specialist was not named, and A's state got parent_sid = P and active_specialists emptied.
- Not observed in real transcripts: only one dismissal notice exists in the 48 h window (session ff325b62, naming architecture-snow-lion, with from= a peer that had also summoned it), so that case cannot tell the two apart. Real frequency is low because most compactions have no carried specialists.
- Measured: a ledger looked up by prev_sid matches Claude Code's invoked_skills in only 19 of 30 events; the current sid's ledger matches in 35 of 36.

**Fix direction (verified):** on source=compact use the event's own session_id as the previous session. A probe with Claude Code 2.1.332 (`claude -p`, then `claude -p "/compact" --resume <id>`) showed that the compact event carries the same session_id as the session that compacted, plus a matching transcript_path.

**Worth keeping:** the recon skill already warns that `.current_session_id` is last-writer and can name a peer; the SessionStart handler does not follow that rule.

**Fix landed:** claude-plugins:917a815 (patch-id 2cea81f63487) — on source=compact the previous session is the event's own session id. Tested by a new python test (peer in the pointer: notice names own specialist, parent_sid stays empty, peer state untouched) and by an end-to-end dispatcher run in a temp project. Not changed: resume and fork still read BUDDY_PREV_SID, where a peer can also be named when sessions resume concurrently (not measured). The shell test that covers the compact path does not run (see the bug filed in claude-plugins on 2026-11-26).

## Closed

claude-plugins:917a815 (on main) sets prev_sid = incoming_sid on source == compact (buddy/scripts/hook_helpers.py:338), so neither parent_sid, the dismissal notice nor the from= marker names a peer.
