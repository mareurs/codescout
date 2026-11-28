---
kind: entry
status: wontfix
title: a write to the main checkout is refused with 'git worktrees detected but workspace(action=activate) has not been called' although the main checkout is the home project, and activate answers 'Already the active home project; nothing changed' without lifting the block
closed: 2026-11-28
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: e15cfd75-25a3-45d1-a567-17b50775b833
severity: low
status_since: 2026-11-28
tool: edit_file
---

## Finding (2026-11-23, systematic debugging, Phase 1)

The title's claim that `activate` does not lift the block is not supported. Measured: the refusal repeats in 20% of cases and the hint is often not followed.

**Query:** `tool_calls` rows with `err_family='worktree_activate_required'`; each refusal joined to the next write call and the next `workspace(activate)` of the same `session_id` (temp tables, `sqlite3 -readonly` on `.codescout/usage.db`).

**Window:** 2026-10-23 to 2026-11-23, UTC.

**Corpus:** 312 refusals in 157 sessions. Clients: claude-code 160, unnamed 145, Visual Studio Code 5, mcptools 2.

**Recovery sample:**
- 307 of 312 refusals (98%) came in sessions with no earlier successful `activate`. The guard works as designed.
- 76 refusals were followed by `activate` before any other write.
- 229 refusals were followed by another write before any `activate`. 165 of them went through, probably by a `workspace=` pin or an `@ack_*` replay (not checked per row). 64 (20% of 312) were refused again.
- 7 refusals had no later write.

**Contradicting evidence:** session `a89efc20`, 2026-11-22 16:01 (the entry's own session). After `activate` (row 412909) no later write was refused with this family; `edit_code` row 412950 succeeded. A write in the main checkout after `activate` also succeeded on 2026-11-23, with 41 worktrees present.

**Code read:** `Agent::activate` sets `project_chosen_this_session = true` (`src/agent/mod.rs:1194`), also for the home project. Only `Agent::new` sets it to false. `Agent.inner` is an `Arc`, shared by every session of one server process.

**Open anomaly:** 5 refusals came after a successful `activate` in the same session: rows 364242, 365295, 365297, 365308 and 365322, all client Visual Studio Code, 2026-11-18. For rows 365295 to 365322 (session `b406b70d`) the earlier `activate` rows are 365079, 365296 and 365314. The cause is not known. A server restart between the calls was not ruled out: the constant `session_id` does not prove there was none.

**Real friction left:** the 64 repeated refusals, and the text `nothing changed` of the `AlreadyHome` hint (`src/tools/config/mod.rs:1145`), which hides that `activate` lifts the block. No fix is made yet.

## Evidence (auto)


- row 412920 · edit_file · il2_structural_edit · 2026-11-22 16:01:37.265 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol — 
- row 412902 · edit_file · worktree_activate_required · 2026-11-22 16:01:24.498 · Write blocked: git worktrees detected but workspace(action='activate') has not been called. Worktrees: [<path>, <path>
- row 423512 · edit_file · worktree_activate_required · 2026-11-23 · recurred on the edit of the frictions readme (session 51c3a5ae); workspace(activate) of the main repo lifted it
- row 412890 · read_file · il1_read_overlaps_symbol · 2026-11-22 16:00:56.223 · source range overlaps named symbol(s): 'headings_outside', 'keep_whole', 'check_whole' and 12 more — hint: Use symbols(name='headings_outside', include_body=true) to read the body directly. Pass force

## Closed

The worktree write guard was removed in 99c43a10b (2026-11-27): an unpinned write is now served when linked worktrees exist, so the refusal no longer exists.
