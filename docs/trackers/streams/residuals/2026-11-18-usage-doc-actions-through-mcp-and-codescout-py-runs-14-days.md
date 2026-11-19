---
kind: entry
status: done
title: 'Usage: doc actions through MCP and codescout py runs, 14 days to 2026-11-18 18:54Z'
closed: 2026-11-18
created: 2026-11-18
direction: memory-and-surface
entry_kind: measurement
log:
- '2026-11-18 done created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-18
---

**Method:** read-only queries on the `tool_calls` table of `.codescout/usage.db`, rows called at or after 2026-11-04 18:54:03 (UTC).

**Command:** `codescout box residuals measure-usage`

**Window:** 2026-11-04 18:56:01.783 to 2026-11-18 18:53:58.655: 105615 calls from 832 sessions. The first row of the whole database is from 2026-10-20 07:30:05.263.

**`doc` through MCP:** 6130 calls from 131 sessions. By `action`:

- update: 2514
- get: 1626
- create: 722
- find: 584
- delete: 258
- append_entry: 219
- move: 143
- event_create: 39
- read: 8
- update_entry: 8
- augment: 3
- event_list: 3
- graph: 1
- link: 1
- list_stale: 1

**`run_command`:** 37430 calls. Those whose command text holds the phrase:

- `codescout py`: 61 runs from 7 sessions
- `codescout call doc`: 11 runs from 4 sessions
- `codescout box`: 36 runs from 2 sessions

**Tools called in the window:** run_command 37430, read_file 19857, grep 13677, symbols 10930, edit_file 8337, doc 6130, edit_code 3798, create_file 2797, memory 994, workspace 702, get_guide 295, references 263

**What the instrument cannot see:**

- It records this machine only. It is not a sample of other users: its rows come from the checkouts and worktrees on this machine, which `project_root` names.
- The `run_command` counts match the text of the command. A call through a shell variable, through `python -m`, through a script that calls codescout, or made by a verb is not counted, so each count is a lower bound. The counts overlap: a command with two phrases is in both.
- A row whose `input_json` is missing or is not valid JSON has no `action` and is counted as `(no action)`.
