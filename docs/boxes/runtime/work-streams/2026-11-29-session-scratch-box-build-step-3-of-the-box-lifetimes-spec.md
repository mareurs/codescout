---
kind: entry
status: done
title: 'Session scratch box: build step 3 of the box lifetimes spec'
closed: 2026-12-17
created: 2026-11-29
entry_kind: stream
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## Now

Merged into experiments (fast-forward): scratch box, 20 commits, tip 73553096e. Gate green on the rebased branch.

## Decisions

- 2026-11-21, operator: a session scratch box lives outside git and disappears; only what was promoted enters git (spec operator decision 3).
- 2026-11-29, operator ("14 days is ok"): a dead session's scratch box expires. While a file in it changed less than 14 days ago, the root box lists it with its open entries and expiry date. Then the root box removes it, open entries included, after it appends one line per dropped entry to `<resident root>/<repo>/boxes/expired.log` (spec operator decision 5, D4).
- 2026-11-29, in the amendment: the owner comes from `Session::from_env()` (`src/cli/boxes/core.rs:211`), so a Codex thread (`CODEX_SESSION_ID`, child mapped to root) gets a box; kinds are `note`, `todo`, `question`, `ruling` (`handoff` left).
- Out of scope: evidence (cited or sealed directories) and workspaces (repo copies) under the resident root. Their retention is [[2026-11-29-resident-scratch-root-has-no-retention-cache-codescout]] and issue `db0811b084ccb409`. Do not give the scratch box's 14-day rule to them: about 55% of resident directories are cited from git.

## Where it is

- 2026-11-29, read from git: branch `experiments` at `f282ca464`. Build steps 1 (`promote`, `end`: plan `docs/superpowers/plans/2026-11-22-box-promote-and-end.md`) and 2 (templates and `new`, `worklog`: plan `2026-11-21-box-templates-and-new.md`) are built: `codescout box help` lists `promote` and `end`, and `codescout box new` lists `worklog`.
- No branch or worktree exists for step 3.

## Evidence behind the amendment

Measured 2026-11-29 by eight mining agents (reports in the claude-plugins session scratchpad, not committed; the numbers that matter are in the spec's § Amendment):

- 206 session-log trackers in 19 repositories: 38% of the tooling-repo logs stopped with open entries; 42% (tooling) and 82% (product) of live logs were idle more than 30 days; the archive sweep lagged 28 to 40 days.
- 1,673 main-session transcripts: 29 to 42% of logs were never read by another session; p90 gap between sessions on one log is 14 days; harness-scratchpad writes grew from 36 sessions (Aug) to 282 (Nov).
- 131 resident directories (99.9 GB): about 55% cited from git, about 8% fully regenerable, at least 16 hold the only copy of a ruling or verdict.

## Anti-goals

- A scratch box that writes inside a checkout or makes a commit.
- An expiry with no listing before it and no `expired.log` line after it.
- One retention rule for scratch notes and for resident evidence.
- A second template system beside `codescout box new`.

## Closed

Swept 2026-12-17. The scratch box is merged and in use. The retention bug for the resident scratch root (2026-11-29-resident-scratch-root-has-no-retention-cache-codescout) is wontfix, closed 2026-12-13.
