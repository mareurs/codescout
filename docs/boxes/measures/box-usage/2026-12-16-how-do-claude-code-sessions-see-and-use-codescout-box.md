---
kind: entry
status: live
title: How do Claude Code sessions see and use codescout box
created: 2026-12-16
entry_kind: probe
log:
- '2026-12-16 live created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-16
---

**Measures:** how Claude Code sessions on one repository see and use `codescout box`. It prints counts only.

```bash
python3 docs/boxes/measures/box-usage/files/<this entry>/box_usage.py \
  --repo . --since 2026-12-02 --until 2026-12-16T18:56 --exclude-session <id of the running session>
```

**Population.** Transcripts of every `~/.claude*` profile for this checkout. An interactive session has `entrypoint` `cli` or `claude-desktop` and at least one tool call. A session is in the window when its first record is (UTC). Subagents are counted apart.

**Groups.** Interactive sessions with 20 or more tool calls, split by whether the session-start block holds the box map (`BOXES (what each takes`). Interactive sessions whose operator never typed the word "box". All subagents.

**Shares.** Sessions with at least one: box call, box call except scratch, index view, `box find`, read, write, `get_guide(topic="box")`, call that addresses each box.

**Not checked:**
- A box call that a script makes, a call through a shell alias, and Codex, agy and OpenCode sessions.
- Text that names `codescout box ...` inside a heredoc counts as a call.
- "Read" includes opening the index.
- An address counts for a box only when it names one box. A collection name that two boxes hold, with no box part, counts for no box.
- The split "with the map" and "without the map" is not an experiment. Sessions differ by date and by task.
- Worktree sessions have their own transcript folder and are not counted.
