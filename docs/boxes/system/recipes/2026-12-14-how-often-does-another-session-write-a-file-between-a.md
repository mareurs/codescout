---
kind: entry
status: open
title: How often does another session write a file between a session's read of it and its own write?
created: 2026-12-14
entry_kind: recipe
last_run: 2026-12-14
log:
- '2026-12-14 open created codescout:86d4386c-de67-42ca-938c-e821f3e04ba0'
question: How often does another session write a path between one session's last read or own write of it and that session's next write, per kind of write?
reads: usage-db
status_since: 2026-12-14
---

**Question:** how often does a write of one session land on a file that another session wrote after the first session last looked at it. This sizes CAP-17 (a write names the version it read).

**Run:** `python3 -I <the attached cap17-count.py> .codescout/usage.db` (set `DAYS=7` for the 7 days before the newest row; 0 or unset is the whole database). A second script, `cap17-shell.py` (same `DAYS`), adds the writes and reads through `codescout box <box> show|edit|close|promote|reaffirm|supersede <entry>`, `codescout call doc` and the shell forms `sed -i`, `>`, `>>`, `tee`, `cp`, `mv`, `git checkout|restore -- <path>` in `run_command` (heredoc bodies cut out; `python` writes and paths under `~` or `/tmp` are not parsed), joined to the file tools by the entry key or doc id (a path under `docs/` by the stem of its name, any other path in full); it parses about 55% of those commands. Last result of the second script, 2026-12-14: 30 days 217 of 27016 writes (0.80%), 7 days 6 of 1718 (0.35%); late writes by kind: shell 59 of 217, `git checkout` of a path 28 of 1284 (2.18%), `box` and `doc` 2 of about 430. About 1 minute on 27769 write calls.

**Reads:** `tool_calls` of `.codescout/usage.db`, read-only: `read_file`, `symbols`, `references` (reads) and `edit_file`, `edit_code`, `create_file` (writes), by `path` in `input_json` and `cc_session_id`, ordered by `called_at`. A write counts when the same session read the path before it. The session's own last write also counts as knowing the file. A conflict is a write of another session on that path after that point and before this write.

**Blind spot:** the script sees only `edit_file`, `edit_code` and `create_file` as writes. It does not see `run_command`: writes through `codescout box`, `codescout call doc` and `codescout py`, and shell edits, are invisible, and so are reads by `cat`. From 2026-12-07 `run_command` is over half of the calls and the three write tools fell to about a quarter of their earlier rate, so the count covers a shrinking share of the writes. A conflict means a peer wrote the same file in the window, not that the two changes clash: the peer may have changed another part of it. `edit_file` fails by itself when its `old_string` changed, so only a changed text that still matches, and `edit_code replace` of a symbol that the peer rewrote, lose a change silently; the script cannot tell them apart. A read through `grep` or `run_command` (`cat`) is not a read here. Paths are as the caller wrote them (relative or absolute), so the same file under two spellings is two paths. usage.db keeps 30 days.

**Last result (2026-12-14, 2026-11-14 to 2026-12-14):** 27769 writes with a path; 19607 of them follow a read of the same path in the same session. In 181 of those (0.92%) another session wrote the path in between, on 71 paths and 47 sessions. By kind of the late write: `edit_file` 158 of 13909 (1.14%), `edit_code insert` 16 of 2428 (0.66%), `edit_code replace` 5 of 2272 (0.22%), `remove` 1 of 765, `rename` 1 of 181. Used for CAP-17.
