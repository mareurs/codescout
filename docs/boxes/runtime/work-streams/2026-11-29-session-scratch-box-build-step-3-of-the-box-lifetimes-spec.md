---
kind: entry
status: open
title: 'Session scratch box: build step 3 of the box lifetimes spec'
created: 2026-11-29
entry_kind: stream
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
status_since: 2026-11-29
---

## Now

(2026-11-29, written by claude-plugins session `8c541498` for a codescout session.) Build step 3 of `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` is not started: it needs a plan, then the build. The spec was amended on 2026-11-29 (commit `5ae8c49ca`, § Amendment (2026-11-29)); build from the amended text.

Next actions, in order:

1. **Verify the state** before anything else: `Lifetime` in `src/librarian/lifecycle/schema.rs` has only `Ledger` and `Stream`; `codescout box new` lists no `scratch` template; `codescout box scratch` answers `NOT SHOWN`. If any of these changed, someone started the work: find them first.
2. **Choose the lifetime shape (spec D1 § How the binary sees it, rewritten 2026-11-29).** The `Temp` mechanism the spec first named is gone (how: [[2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and]]): `schema::Lifetime` is `{ Ledger, Stream }`, `take_lifetime` (`src/cli/boxes/templates.rs:168`) refuses `lifetime: scratch`, and a `docs/trackers/temp/` folder makes every box command refuse with `OLD_LAYOUT` (`src/librarian/lifecycle/layout.rs:24`). Pick (a) `Lifetime::Scratch` back as a third value (recommended, medium confidence) or (b) a `stream` that the second root makes scratch; place the collection under `docs/boxes/<box>/<collection>` inside the resident root, as `place()` (`layout.rs:126`) and `load_collection_dir` (`src/librarian/lifecycle/collection.rs:323`) expect. Verified by the writer at `f282ca464`.
3. **Check Codex liveness** (spec § Not verified): does `SessionRegistry::resolve` (`src/librarian/session_registry.rs`) report a live Codex thread as `Live`? If it says `UnresolvableHere`, the expiry would remove a live Codex thread's box after 14 idle days.
4. **The plan is written:** `docs/superpowers/plans/2026-11-29-scratch-box.md` (shape (a), chosen by the operator on 2026-11-29). Steps 1-3 above are its first checks; execute it after the anchored-specs Task 5 has anchored this spec.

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
