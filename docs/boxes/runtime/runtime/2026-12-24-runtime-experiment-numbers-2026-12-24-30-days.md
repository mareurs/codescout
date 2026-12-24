---
kind: entry
status: done
title: Runtime experiment numbers, 2026-12-24, 30 days
closed: 2026-12-24
created: 2026-12-24
entry_kind: measurement
log:
- '2026-12-24 done created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
topics:
- runtime-experiment
---

Filed by `codescout box runtime/runtime measure` on 2026-12-24. Window of every number: 2026-11-25 to 2026-12-24 (30 days, UTC dates).

## Emergence

Method: read the collection readmes `docs/boxes/<box>/<collection>/readme.md` for the line `**Grown from:** [[runtime-runtime]]` or `[[runtime]]`; read the `log:` of each `runtime/runtime` entry, archived ones included, for a change to `promoted`; read the `decision` entries of `runtime/runtime` with no `archived:` line for `not_a_box`.
Window: 2026-11-25 to 2026-12-24 (30 days, UTC dates). Grown boxes are counted as they stand now, not by date; promotions are counted by the date of their log line; rejections are counted as they stand now.

- grown boxes: 0
- promoted out of runtime in the window: 1 (2026-11-27-e7c-2-task-4-residuals-cli-move-rows-a-trivial-door-row-a)
- rejected candidates: 0

Blind spot: the files only. A box whose readme lacks the `Grown from` line is not counted, and neither is a promotion whose `log:` line was edited away. An entry created before this verb existed has no promotion history except its `log:`. A rejection in an archived entry is not counted.

## Closure

Method: read the `log:` of each `runtime/runtime` entry, archived ones included. An entry is opened by a `created` item with a non-terminal status (or a change from a terminal status to a non-terminal one) and closed by a change to `done`, `dropped`, `promoted`, `superseded` (the terminal statuses of the ledger's readme). An entry created with a terminal status is neither opened nor closed. The net open count at the end of a week is the number of entries whose last log item up to that day leaves them non-terminal.
Window: 2026-11-25 to 2026-12-24 (30 days, UTC dates), by ISO week; the first and last week are clipped to the window.

- 2026-W48: opened 9, closed 2, net open 20 (to 2026-11-29)
- 2026-W49: opened 2, closed 1, net open 21 (to 2026-12-06)
- 2026-W50: opened 6, closed 7, net open 20 (to 2026-12-13)
- 2026-W51: opened 14, closed 5, net open 29 (to 2026-12-20)
- 2026-W52: opened 0, closed 1, net open 28 (to 2026-12-24)
- oldest open entry: 2026-11-22-review-of-the-runtime-box-on-2026-12-22-worked-failed-or, 32 days
- entries with no readable log: 0

Blind spot: the `log:` lines only. An entry whose `log:` is missing, cut off or edited by hand is in none of these counts (it is named above); an entry created before this verb existed has only the history its `log:` holds; the status in the frontmatter is not read, so an edit that skipped the log is not seen.

## Navigation

Method: read `.codescout/usage.db`, the usage.db the door writes for this checkout (the main checkout's file when this is a linked worktree), table `tool_calls`. A session is a `cc_session_id` with at least one `call:box` row in the window; a subagent shares its parent's session id, so its box calls count under the root session. A session is root-first when its first such row has `key` null and verb `open`. A refusal is a `call:box` row whose `error_msg` holds `no collection`. A memory row is a `memory` row whose input has `box` equal to `runtime`, whatever its action (reads, lists and writes).
Window: 2026-11-25 to 2026-12-24 (30 days, UTC dates), by `called_at`.

- root-first sessions: 458 of 612
- box calls that named no collection: 185
- memory rows with box runtime (reads, lists and writes): 0

Blind spot: the rows of that database only: the door writes the rows of linked worktrees into it too, and the rows of other clones of the repository and of other machines are not in it. A subagent's call can be the first `call:box` row of its session, so a session whose subagent opened the root view first counts as root-first. A row that names a `caller` (the SessionStart hook of codescout-companion sets it when it opens the root view) is left out; a row written before the hook set it, or by an older binary, has the same `key` null and verb `open` as an agent's, so such a session counts as root-first even when the agent never opened the root view. A session that began before the window counts from its first row in the window. A row with no `cc_session_id` is left out. A `call:box` row exists only for a call made through the binary with `usage.db` present. The transcript count of "where should this go" is a manual probe and is not here.
