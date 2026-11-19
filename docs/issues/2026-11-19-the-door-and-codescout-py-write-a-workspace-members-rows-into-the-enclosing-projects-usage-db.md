---
kind: bug
status: open
title: The door and codescout py write a workspace member's rows into the enclosing project's usage.db
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-19
severity: low
unverified: Read from the code and from the directory layout of this repository; not reproduced with a running server and a member project, and no fix exists.
---

# BUG: The door and codescout py write a workspace member's rows into the enclosing project's usage.db

## Summary

For a workspace member that the server finds from a manifest, the server records its calls in `<member>/.codescout/usage.db` with `project_root = <member>`. The door (`codescout call`, and `codescout py`, which calls it) names its project with `write_lock::lock_root`: the nearest directory holding `.codescout/project.toml`, else the git root. A member found from a manifest has no `project.toml`, so a door call for it lands in the enclosing project's database, with the enclosing project's root as `project_root`.

## Class fit

The cluster `value-correct-in-a-frame-its-name-does-not-state` is a value that is exact in one frame and published under a name that states another. The door's root is exact in the frame "the directory that holds a `project.toml`", and the database it picks is published under the name "the project's usage.db", which the server reads in the frame "the directory the project was activated at". For a member with no `project.toml` the two frames name different directories. It differs from the class's other members in that both frames are root notions of the same codebase, one in `src/cli/write_lock.rs` and one in `src/agent/mod.rs`.

## Symptom (Effect)

Door rows for calls made against a member are counted in the enclosing project's `usage.db`, while the server's rows for the same member are in the member's own database. A reader of the member's database sees only server calls; a reader of the enclosing database sees door calls of every member beside the enclosing project's own. No wrong data is written and no file is created: the door writes only into a database that already exists (the enclosing project's does).

## Reproduction

Not run end to end. Read from the code:

- The server: a member found from a manifest is promoted by `Agent::activate_within_workspace` (`src/agent/mod.rs`, near :1848-2003), which takes the member's directory as the project root. `UsageRecorder::write_content` (`src/usage/mod.rs`, near :290-311) takes `p.root` of the project the call ran in, so the row goes to `<member>/.codescout/usage.db` with `project_root = <member>` (a linked worktree maps the database onto the main checkout).
- The door: `call_tool` (`src/cli/call.rs`) passes the resolved project to `usage::door::record_call`, which takes `write_lock::lock_root(project)` as the root (`src/usage/door.rs`). `codescout py` passes `env.root`, which is `lock_root_for(start, git_root)` (`src/cli/py/env.rs` near :129-131), as `CODESCOUT_PROJECT` (`src/cli/py/run.rs` near :202), and `codescout.py` hands it to `codescout call ... --project`.
- A second layout: a server started in a plain subdirectory takes the canonical working directory as its root with no upward walk (`src/server.rs` near :3538, `src/agent/mod.rs` near :1023-1027), while the door walks up to the nearest `project.toml` or the git root. A door call from that directory and the server's calls there use different databases.

## Environment

Branch `feat/door-usage-20261118`.

## Root cause

Two functions decide "the project's root" and they disagree for a member with no `project.toml`. The server's root is where the project was activated; the door's root is `lock_root` (the write-lock root), chosen so the door and `codescout py` lock the same project. The door's usage recording reuses it as the database root.

## Evidence

This repository's workspace members hold a `usage.db` and no `project.toml` (checked 2026-11-19 in the main checkout): `crates/codescout-embed/.codescout/` has `usage.db`, `libraries.json`, `write.lock` and no `project.toml`; `crates/librarian-mcp/.codescout/` has `usage.db`, `write.lock` and no `project.toml`. The root `.codescout/project.toml` exists. A door call with `--project crates/codescout-embed` therefore resolves to the root, and writes into the root's `usage.db`.

## Hypotheses tried

N/A. The divergence follows from reading the two root rules.

## Fix

Two directions:

1. Give the door the server's root notion: one function that both the server's activation and `lock_root` call, or a door-side lookup that stops at a directory holding a `.codescout/usage.db` before it reaches `project.toml`. The write lock should keep its current root, or move with it, as a decision of its own.
2. Keep the door's database choice and record the member in `project_root` (today the column holds the lock root, the enclosing project's), so a reader can still tell a member's door rows from the enclosing project's.

Not fixed yet; no fix commit.

## Tests added

None. A fix needs a test with a git root that has `project.toml` and a `usage.db`, plus a subdirectory that has a `usage.db` and no `project.toml`, and an assertion on which database takes the door's row.

## Workarounds

Add a `.codescout/project.toml` to the member: its lock root is then the member, and the door writes into the member's database (see `a_sub_project_writes_into_its_own_database` in `src/usage/door.rs`).

## Resume

Decide the direction with the controller. Start at `lock_root` in `src/cli/write_lock.rs` and `record_call` in `src/usage/door.rs`; check the member layout with `workspace` discovery in `src/agent/mod.rs` before changing the root. Run `cargo test --lib usage::`, `cargo test --test cli_call` and the py tests that cover `env.root`.

## References

- `src/usage/door.rs` (`record_call`), `src/cli/write_lock.rs` (`lock_root`), `src/cli/py/env.rs`, `src/cli/py/run.rs`
- `src/agent/mod.rs` (`activate_within_workspace`, `Agent::new`), `src/server.rs` near :3538, `src/usage/mod.rs` (`write_content`)
- `docs/issues/2026-11-19-a-dropped-door-row-leaves-no-line-in-usage-dropped-rows-log.md` (a sibling door-usage gap)
