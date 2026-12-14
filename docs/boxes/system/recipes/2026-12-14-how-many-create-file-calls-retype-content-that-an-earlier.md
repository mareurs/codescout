---
kind: entry
status: open
title: How many create_file calls retype content that an earlier call of the session already showed?
created: 2026-12-14
entry_kind: recipe
last_run: 2026-12-14
log:
- '2026-12-14 open created codescout:86d4386c-de67-42ca-938c-e821f3e04ba0'
question: How many create_file calls retype content that an earlier call of the same session already showed, and how many bytes is that?
reads: usage-db
status_since: 2026-12-14
---

**Question:** how many `create_file` calls write content that the model could have taken from a file or a buffer, because an earlier call of the same session already showed it.

**Run:** from the repository root, `python3 -I <the attached cap20-count.py> .codescout/usage.db [loose]` (set `DAYS=7` for the 7 days before the newest row; 0 or unset is the whole database). The attached file is in `files/<entry key>/` of this box. About 1 minute on 3412 `create_file` calls. Without `loose` a call counts when 2 of 3 long distinctive lines of its content occur in the `output_json` of an earlier call of the session; with `loose`, 1 of 3 (an upper bound).

**Reads:** `tool_calls` of `.codescout/usage.db`, read-only (`mode=ro`): `input_json` of `create_file` (only calls with content of at least 500 characters) and the `output_json` of every earlier call of the same `cc_session_id`.

**Blind spot:** a line is a proxy for the content, so a new file written after a similar one counts in `loose`. Content copied with `cp` is not a `create_file` call. Content that an earlier session showed is not seen. The text of an `output_json` is what the caller received, so a buffered result counts as its envelope. usage.db keeps 30 days.

**Last result (2026-12-14, 2026-11-14 to 2026-12-14):** 3171 calls with content of at least 500 characters (23.3 MB). Strict: 87 calls (2.7%), 0.34 MB (1.4% of the bytes); shown by `read_file` 63, `run_command` 22, `grep` 2. Loose: 302 calls (9.5%), 2.09 MB (9%). Used for CAP-20 (`docs/trackers/capability-proposals.md`), which is deferred on this count.
