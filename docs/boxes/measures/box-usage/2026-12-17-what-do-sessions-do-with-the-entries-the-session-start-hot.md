---
kind: entry
status: live
title: What do sessions do with the entries the session-start hot view shows
created: 2026-12-17
entry_kind: probe
log:
- '2026-12-17 live created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Measures:** what sessions do with the entries that the session-start hot view shows, and where they work instead. It prints counts only.

```bash
python3 docs/boxes/measures/box-usage/files/<this entry>/hotuse.py 2026-12-02
```

The argument is the first day of the window (UTC, by the first record of a session).

**Population.** Transcripts of every `~/.claude*` profile for this checkout. An interactive session has `entrypoint` `cli` or `claude-desktop` and at least 3 tool calls. The view texts come from the `SessionStart` attachment of the session.

**What it prints, per collection that a view showed:**
- sessions that got a view of it, and entry lines shown per session;
- sessions that touched the collection: its path or address occurs in an input of a tool call of that session;
- shown entries touched: the full key, or the key without its date cut at 28 characters, occurs in an input of a tool call of that session (strict, loose).

It also lists the collections that sessions touched at least 3 times and that no view showed.

**Not checked:**
- A touch is not use of the view. An agent may read an entry in the block and rightly leave it; that leaves no trace. An agent may touch an entry that it found by itself.
- There is no counterfactual: the numbers do not say what another pick would have done.
- A collection renamed inside the window counts under both names.
- Codex, agy and OpenCode sessions, worktree sessions and subagents are not counted.
