---
kind: entry
status: live
title: 'Recon frictions: grep and read calls from the first touch of a cited file to the filing (33 sessions, 23 windows)'
created: 2026-12-14
entry_kind: measurement
log:
- '2026-12-14 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/replay.py
status_since: 2026-12-14
topics:
- semantic-search
- recon
---

**Probe:** [[2026-12-14-does-the-wrong-claim-of-a-recon-friction-bring-its]] (the struggle count of its spec, step 4). Context for that probe, not a rate of it.

**Rule, fixed before the numbers were seen:** for each of the 33 labelled frictions, read the transcript of the session that filed it. The window starts at the first tool call whose input names a code path cited in the friction, and ends at the call that files the friction (`--kind friction`). Count the calls in the window by class: `semantic` (`search_by_description`, and the old name `semantic_search`), `grep` (`Grep`, glob/find, and a shell call with `rg` or `grep`), `read` (`Read`, `read_file`, a shell `cat`/`head`/`tail`/`sed -n`), `symbols` (`symbols`, `references`, `symbol_at`, `tree`), `other`. Script: `replay.py struggle` at `2c3b43af9`; the count is by call, from the transcript, never from what the model said.

**Result (2026-12-14):** all 33 transcripts exist and all 33 show the filing call. In 23 of 33 sessions a call names a cited path before the filing; in the other 10 the agent never named a cited path in a tool input before it filed (it may have found the fact another way, or named the file differently).

| In the 23 windows | Value |
|---|---|
| calls in the window, median | 124 (max 4,083, one very long session) |
| grep calls, median | 38 |
| read calls, median | 32 |
| symbols calls, median | 6 |
| sessions with 10 or more grep calls | 19 of 23 (one session has none) |
| semantic search calls | 4, in 3 of 23 sessions |

**What this shows:** in these sessions, agents that were working on the area where a plan later proved wrong did their navigation with grep and reads. Semantic search was almost absent (4 calls against 38 grep calls per session at the median). It does not show why: the tool may not have been in view, or the agent may not have thought of it.

**What it does not show:** that the grep calls were a struggle with the wrong claim. A window holds all the work the session did after it first touched the file, so most of its calls are not about the claim; the maximum of 4,083 calls is a whole implementation session. The classes come from tool names and a regex on shell commands, so a shell call that mixes `grep` and `cat` counts once, as grep, and 10,457 calls in the 33 whole sessions are `other`. A narrower window (from the first mention of the wrong claim) needs a rule that reads the model's text, which this count avoids.

**Data:** the attached `struggle.json` holds one row per session (key, session id, window calls, counts); the transcripts stay on this machine.
