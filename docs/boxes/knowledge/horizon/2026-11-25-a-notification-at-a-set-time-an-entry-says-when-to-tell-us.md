---
kind: entry
status: open
title: 'A notification at a set time: an entry says when to tell us, and something delivers it'
created: 2026-11-25
entry_kind: idea
log:
- '2026-11-25 open created codescout:a5f8cd5e-dfe7-4626-ba3f-9266eec239a6'
source: 'session a5f8cd5e, 2026-11-26: the 2026-12-07 re-measure of semantic_search use'
status_since: 2026-11-25
when: later
---

**Idea.** An entry, or a person at the prompt, says "tell me on 2026-12-07", and something tells them on that date. The date, the question and the command to run travel with the request.

**What exists today.**
- `revisit_by` (YYYY-MM-DD) on an entry in a deferred status returns it to the hot view on that date (this readme; `src/librarian/tools/create_lifecycle.rs`). A memory entry gets one 90 days out (`MEMORY_REVISIT_DAYS` in `src/cli/boxes/write.rs`). The session opener prints the hot view.
- Claude Code has three schedulers (docs `routines.md` and `desktop-scheduled-tasks.md`, read 2026-11-26; I tried none). `CronCreate` and `/loop` live in one session and end with it. A cloud scheduled task (`/schedule`) runs from a fresh clone, so it cannot read a local git-ignored file such as `.codescout/usage.db`. A Desktop local task reads local files and can run once at a future time when it is asked for in a Desktop session, but it fires only while the app is open and the computer awake; a missed run gets one catch-up run on wake. The docs name a notification only for a catch-up run; a result is read in the task History.

**What is missing.** A delivery that needs no open session. `revisit_by` is read when someone opens a session or runs a box command, so nobody is told that the date arrived. It exists only for deferred entries, and it carries no command to run on that date.

**The need, twice.**
- 2026-12-07: re-measure `semantic_search` use after the SubagentStart hook change of 2026-11-23, with the queries in [[2026-11-10-semantic-search-is-almost-unused]].
- [[2026-11-21-a-linked-worktree-gates-once-at-integration-no-baseline-of]] says "after ten counted integrations or after 30 days": a date, a question and nobody to ask. The operator says the need came up before; a search of the live entries for "remind", "notification after" and "wake at a time" found no entry that records it.

**To settle before building.** Who is told: the session that filed it, any session, or the operator? Through which channel: a push, or a first line at the next session start? Does the entry hold the command, and who runs it?

**What would show it unneeded.** If the hot view already reaches the operator within a day of the date, a push adds little. Count how many `revisit_by` entries sat due and unseen for more than a week.
