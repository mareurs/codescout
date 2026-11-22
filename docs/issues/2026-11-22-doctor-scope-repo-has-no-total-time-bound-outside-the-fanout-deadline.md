---
status: open
opened: 2026-11-22
closed:
severity: medium
owner: marius
related: []
title: 'BUG: doctor(scope="repo") has no total time bound: the per-member git reads before the fan-out deadline and the 15 scans after it are unbounded, and the cost grows as worktrees opt in'
tags:
- cluster/guard-narrower-than-its-name
kind: bug
unverified: 'Not established: the time of doctor(scope="repo") with most checkouts opted in (measured only with 6 of 36); how the time splits between plan_members, the fan-out and the 15 scans (no per-phase timing was taken); whether the 60 s server guard has fired on a real doctor call.'
---

# BUG: doctor(scope="repo") has no total time bound: the per-member git reads before the fan-out deadline and the 15 scans after it are unbounded

## Summary

On a repository that reads its derived index (E4d), `librarian(action="doctor", scope="repo")` plans one member per checkout of the repository and reads each member's opt-in and name with git, one member at a time, on the async worker (`plan_members`, `src/librarian/tools/doctor/population.rs`). The fan-out deadline (`fanout_budget`, half the tool timeout: 30 s) is started only after that planning, and it bounds only the wait for the members' index reads. The 15 file-grain scans that run after the fan-out have no bound either. The only bound on the whole call is the server's 60 s tool timeout, and `doctor` is not exempt from it (`tool_skips_server_timeout`, `src/server.rs`). Past 60 s the call returns a timeout error and no report, which is the whole-report refusal E4d-R14 exists to prevent.

## Class fit

The fan-out deadline is named and documented as doctor's time budget for the derived read ("read by one fan-out against one deadline"), and everyone reasons with that name. Its coverage is narrower: it starts after the planning step's serial git reads and stops before the file-grain scans, so the two phases whose cost grows with the number of checkouts are bounded by nothing but the server guard. Unlike a guard that checks a subset of inputs, this one covers a subset of the call's phases.

## Symptom (Effect)

- Measured in Task 3c of E4d (`task-3c-report.md` § measurements): `scope=repo` took 39.3 s with 4 index refreshes and 15.2 s with 1 refresh, on 36 checkouts: 6 served from their derived index, 30 from the old catalog (worktrees whose commit predates the opt-in line). The report was 3,033 rows, 2,664,571 B.
- Today's figure is under the 60 s guard. No timeout has been observed.

## Reproduction

Not reproduced as a timeout. To measure: in a linked-worktree session of this repository, run `librarian(action="doctor", scope="repo")` after a commit lands on the main checkout (so its index refreshes), and time it.

## Environment

`feat/e4d-doctor-scanner-hexlint-20261121` at `ef5d1936e` and later; host "ripper"; 36 checkouts of codescout (the main checkout plus its linked worktrees).

## Root cause

Read from the code (line numbers at `ef5d1936e`):

- `read_derived_checks` calls `plan_members` (`population.rs:716`) before it sets the deadline (`:725`: `tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs)`).
- `plan_members` is a synchronous function called on the async worker. For each linked worktree at `scope=repo` (`list_git_worktrees`) and each umbrella member it calls `opt_in_state` and `checkout_name`, which read git, one member after another.
- The deadline is passed to `read_members` only. The 15 `scan_*` file-grain scans that run after `read_derived_checks` returns have no deadline.
- `tool_skips_server_timeout` exempts `index`, `index_library`, `run_command` and `librarian(action="reindex")`; its comment names `doctor` as an ordinary call that keeps the runaway protection. `DEFAULT_TOOL_TIMEOUT_SECS` is 60.

Why the cost grows: each rebase of a worktree onto a commit that has the opt-in line turns one of the 30 old-catalog members into a derived member. That member adds its documents (about 2,800 here) to every file-grain scan and its index read (and any refresh) to the fan-out.

## Evidence

See Symptom. The figures are from the Task 3c report; the code facts above were re-read on 2026-11-22 (`population.rs` `plan_members` and `read_derived_checks`, `fanout.rs` `fanout_budget`, `server.rs` `tool_skips_server_timeout`).

## Hypotheses tried

N/A. Filed from the final whole-branch review of E4d (Important I4); not investigated further.

## Fix

Not fixed. Options named by the final review:

1. Run `plan_members` in one `spawn_blocking`, with the members' git reads concurrent (t3cm4), and start the deadline before planning, so planning and the fan-out share one budget.
2. Cap the derived members of `scope=repo` and name the rest `pending` in `summary.served` and `summary.not_run`, as a member still opening at the deadline is named today.

Either way, measure `scope=repo` with most checkouts opted in before the cutover, and give the file-grain scans a budget or a per-call figure.

## Tests added

N/A: not fixed. A fix needs a test that a planning step slower than the budget yields a report with the late members `pending`, not a timeout.

## Workarounds

Use `scope=project` (the default) or `scope=umbrella`; both measured at 6-20 s.

## Resume

Start at `read_derived_checks` in `src/librarian/tools/doctor/population.rs`. Decide between the two fix options with the operator, then add the timing test first.

## References

- Final whole-branch review of E4d, Important I4: `.superpowers/sdd/2026-11-21-artifact-identity-plan-e4d-doctor-scanner-hexlint/final-review.md`.
- Task 3c report, measurements and concern 3: `.superpowers/sdd/2026-11-21-artifact-identity-plan-e4d-doctor-scanner-hexlint/task-3c-report.md`.
- Ledger ruling P30 (this bug is filed, not fixed) and the deferred minor t3cm4: `.superpowers/sdd/2026-11-21-artifact-identity-plan-e4d-doctor-scanner-hexlint/progress.md`.
