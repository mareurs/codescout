---
kind: entry
status: fixed-verified
title: '106 of 254 unrecovered failure windows in 3 days start with a native tool that the companion hook blocks, and 140 parallel siblings get only `BLOCKED (see previous message)`'
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: hint-ineffective
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: med
status_since: 2026-11-28
tool: pre-tool-guard hook
---

**Measured 2026-11-21, session 150acfa9 (deep audit).**

**Corpus:** Claude Code transcripts of this project in the 4 profiles, main sessions and `subagents/` files, events from 2026-11-18T09:31:36 UTC to 2026-11-21 about 09:30 UTC, the auditing session left out. 269 sequences, 26,825 tool calls, 1,281 failed calls. Records of one session id found in two profiles are counted once (by record `uuid`).

**Script:** `digest.py` and `count.py` in the scratchpad of session 150acfa9 (`…/scratchpad/mine/`; a scratchpad is not kept). A call is failed when `is_error` is set, or the result starts with `{ "ok": false`, `error:` or `BLOCKED`. A *window* starts at a failed call whose NEXT call is also failed, is the identical call, or is a shell or native route after a codescout failure. A failed call that the next call fixed is not a window: 740 of the 1,281.

**Result:** 254 windows. Grouped by the first failed call of the window:

| Windows | Family |
|---|---|
| 106 | a native tool (`Read`, `Grep`, `Glob`, `Bash`, `Edit`) blocked by `PreToolUse` |
| 39 | `read_file`: source range overlaps a named symbol |
| 12 | librarian-managed artifact refusal |
| 11 | `edit_file`: edit contains a symbol definition |
| 10 | no such tool |
| 7 | a parameter the tool does not have |
| 69 | the other families, at least 24 of them (the script printed the 30 largest) |

In the 254 windows, 140 calls got only `PreToolUse:… hook error: BLOCKED (see previous message)`. The longest run of failed calls per window: 1 in 51 windows, 2 in 137, 3 in 57, 4 in 8, 5 in 1. Beside the windows, 77 more blocked `Read` calls were fixed by the next call.

**The shape, read in samples** (`[window 9ba5c9a4/agent-a9e21f9e639c44b4 2026-11-18T14:31:29]`, `[window 65d9443f/agent-a6c7be7e8b4e9845 2026-11-19T14:21:05]`, `[window 71d13fb6/agent-ad3b1c313dd8beff 2026-11-19T17:27:14]`): a subagent opens its work with 2 to 4 parallel native `Read` calls on the files its brief names (a task brief or report under `.superpowers/sdd/`, a plan, a diff in a scratchpad). The first gets the full redirect, the siblings get the pointer. The next call is `ToolSearch("select:mcp__codescout__read_file,…")`, then the same reads through `read_file`. So each such start costs 2 to 4 failed calls and one `ToolSearch` before the first byte is read.

**Why it is in the ledger and not under Healthy:** the redirect is obeyed, but not on the next call. The agent cannot obey it until it loads a deferred tool, and the redirect text does not say so. The pointer text is by design for a parallel batch of one caller (`pre-tool-guard.mjs`, `claimWindow`), and each pointer is still one failed call.

**Recovery sample:**
- `[window 9ba5c9a4/agent-a9e21f9e639c44b4 2026-11-18T14:31:29]`: 3 blocked `Read`, then `ToolSearch` for 7 codescout tools.
- `[window 65d9443f/agent-a6c7be7e8b4e9845 2026-11-19T14:21:05]`: 3 blocked `Read`, then `ToolSearch` for 4 tools.
- `[window 71d13fb6/agent-ad3b1c313dd8beff 2026-11-19T17:27:14]`: 2 blocked `Read`, then 2 `read_file` calls that worked (the tools were already loaded).
- Three Haiku miners that read all the windows of a third of the corpus each report the same shape: "about 45 windows … ToolSearch then `cs.read_file`, 2 calls, plus 1 to 2 refused siblings" (F-01), "about 17 windows seen" in a partial read (F-02), "17 windows, plus native Grep/Glob blocks in 2 more" (F-03). Their counts are estimates; the 106 is the script's.
- Not sampled: the windows where the blocked tool was `Bash`, `Edit` or `Glob`.

**Wanted, in order:** (1) the dispatching side: a subagent brief, or the SubagentStart context the companion already injects, names the `ToolSearch` select line, so the first call of a subagent loads the tools; (2) the redirect text of the hook names that select line when it blocks; (3) a parallel batch of blocked calls gets one refusal that lists every path of the batch with its `read_file` form.

**Limits:** one project, 3 days, a period of heavy subagent-driven work. The classifier of the first failed call is a list of substrings in `count.py`; 69 windows fell in the small families, which nobody read one by one. `usage.db` cannot show this family at all: a blocked native call never reaches the MCP server.

## Closed

Commit f440129 in claude-plugins: the SubagentStart text carries the ONE ToolSearch select line, and the pre-tool-guard deny and its repeat pointer name the tool and how to load it. This meets Wanted (1) and (2) and the ToolSearch part of (3); the batch does not list every path.
