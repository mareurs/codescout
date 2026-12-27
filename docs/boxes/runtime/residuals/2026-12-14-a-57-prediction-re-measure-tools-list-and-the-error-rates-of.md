---
kind: entry
status: open
title: 'A-57 prediction: re-measure tools/list and the error rates of the touched tools on 2026-12-28'
created: 2026-12-14
entry_kind: measurement
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Due:** 2026-12-28 (14 days after the A-57 surface cut ran in the live server, 2026-12-14). Source: `codescout box codescout/prompt-hamsa show a-57` (the prediction paragraph holds the thresholds).

**What to measure**
- (a) `python3 scripts/probe_tool_surface.py`: `tools/list` must be at most 21,322 chars (24,322 minus 3,000). It measured 20,495 on 2026-12-14; budget `TOOL_SURFACE_CHAR_BUDGET` is 21,000.
- (b) The error rate of each touched tool over 2026-12-14 to 2026-12-28 in `.codescout/usage.db` (open it read-only; leave out the benchmark clients `probe`, `timing`, `t4-measure`, `mcptools`) must stay within +1.5 points of its baseline: `edit_file` 2.84%, `memory` 2.93%, `symbols` 0.40%, `references` 2.73%, `workspace` 1.88%, `run_command` 0.13%, `search_by_description` 0.00%, `tree` 5.00%.
- (c) Fewer than 1 call in 500 of a touched tool carries a removed key (`frontmatter`, `scope`, `interactive`, `box`, `kind`, `fields`, `new_title`, `status`, `name`, `language`). Count them with the query that the A-57 Gap paragraph used; a `memory` call that carries `box` gets no "not applied" note any more, so the notes alone undercount.
- (d) Holds by construction: `references` no longer names `call_graph` in a refusal, so no session can follow it with `grep`.

**Interim, 2026-12-27 (A-76 session):** (a) and most of (b) are inside the limits; `search_by_description` is not (its errors were all `include_memories`, fixed 2026-12-15) and `memory` errors are mostly reads of a missing topic. (c) is broken for `memory`: 3 of 351 calls carry `box`. The surface changed again in 41ea5c253, merged and not installed, so the live window of this check is clean if it runs before that install.

**Rule:** a tool that breaks (b) or (c) has that one parameter restored, as A-57 says. `usage.db` keeps 30 days, so the baseline window ends 2026-12-30; the baseline rates above are the copy that survives.

**Close:** `done` with the numbers in the A-57 entry's Outcome paragraph; `dropped` with a reason if the surface changed again before the date.
