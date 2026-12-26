---
kind: entry
status: landed
title: 'doctor(scope="repo") has no total time bound: the per-member git reads before the fan-out deadline and the 15 scans after it are unbounded, and the cost grows as worktrees opt in'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: med
status_since: 2026-12-04
unverified: 'Not established: the time of doctor(scope="repo") with most checkouts opted in (measured only with 6 of 36); how the time splits between plan_members, the fan-out and the 15 scans (no per-phase timing was taken); whether the 60 s server guard has fired on a real doctor call.'
---

## Summary

On a repository that reads its derived index (E4d), `librarian(action="doctor", scope="repo")` plans one member per checkout of the repository and reads each member's opt-in and name with git, one member at a time, on the async worker (`plan_members`, `src/librarian/tools/doctor/population.rs`). The fan-out deadline (`fanout_budget`, half the tool timeout: 30 s) is started only after that planning, and it bounds only the wait for the members' index reads. The 15 file-grain scans that run after the fan-out have no bound either. The only bound on the whole call is the server's 60 s tool timeout, and `doctor` is not exempt from it (`tool_skips_server_timeout`, `src/server.rs`). Past 60 s the call returns a timeout error and no report, which is the whole-report refusal E4d-R14 exists to prevent.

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

Planning half landed (option 1, chosen by the operator 2026-12-04): `plan_members` (`src/librarian/tools/doctor/population.rs`) is async; it lists the candidates, then reads each one's opt-in and name with git at once, each in `spawn_blocking`, under the deadline that `read_derived_checks` now starts before planning. A member git has not answered for is `OptIn::Late`, named `pending` in `summary.served` with a `not_run` reason. Test `a_member_git_has_not_read_by_the_deadline_is_planned_late` fails when the deadline is removed from the await. Still open: the 15 file-grain scans after the fan-out have no bound, and `scope=repo` has not been timed with most checkouts opted in.

History: options named by the final review:

1. Run `plan_members` in one `spawn_blocking`, with the members' git reads concurrent (t3cm4), and start the deadline before planning, so planning and the fan-out share one budget.
2. Cap the derived members of `scope=repo` and name the rest `pending` in `summary.served` and `summary.not_run`, as a member still opening at the deadline is named today.

Either way, measure `scope=repo` with most checkouts opted in before the cutover, and give the file-grain scans a budget or a per-call figure.

## Timing — 2026-12-05

`codescout call librarian '{"action":"doctor","scope":"..."}'` from the main checkout, 13 checkouts, binary with the planning half: `scope=project` 7.2 s (440,801 B); `scope=repo` 48.5 s (4,231,969 B, 4,787 rows). The report named two members `pending` (the fan-out deadline, 30 s, cut them) while the call still took 18 s more, which is the file-grain scans and the render; no figure splits those two. So the planning half works, and the whole call is 11.5 s under the 60 s tool timeout. Not measured: which scans take the 18 s, and how the figure grows as checkouts opt in.

## Per-phase timing — 2026-12-05

Temporary `eprintln` laps in `doctor.rs` (removed again, not committed), release build, 13 checkouts, `scope=repo`, three runs:

- **Cold** (two members still refreshing): 46.6 s. The derived read took 30.04 s, which is the fan-out deadline; two members were named `pending`. The scope setup plus `scan_entry_defined_twice` took 8.5 s, 14 more scans took 0.24 to 1.7 s each (about 8 s together), the render about 0.1 s.
- **Warm** (the same call twice more): 14.8 s and 14.8 s. The derived read took 0.35 s, the scans about 14.4 s (the first segment 5.4 to 5.7 s).

So the 48.5 s of the first timing was a cold refresh that ran into the deadline. The steady cost is the file-grain scans, about 14.4 s, and the worst case is the 30 s deadline plus that, 46 to 49 s: 11 to 14 s under the 60 s tool timeout. The scans have no bound, so the margin shrinks as the documents grow. Not measured: how the scan time grows with the number of derived members.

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

## Timing — 2026-12-08

One run of `codescout call librarian '{"action":"doctor","scope":"repo"}'` from the main checkout, binary of `01926805b`, 15 members served, all `derived` (every checkout is opted in), none `pending` (`not_run` empty): 40.9 s wall, 5,258 rows, 4,659,512 B. That is 19 s under the 60 s tool timeout, and it is about 2.8 times the warm figure of 2026-12-05 (14.8 s, 13 checkouts, 2 members still on the old catalog). No timeout, no truncated report. Not known: whether this run refreshed any index (cold) or read them warm, because the run is not split by phase; the margin therefore reads as a worst case of one run, not as a trend. The open half is unchanged: the 15 file-grain scans have no bound, and the run time rose when every member became a derived member. The decision for the operator stays the one under Resume: give the scans a budget, or cap the derived members of `scope=repo`.

## Decision — 2026-12-08

The operator chose option C: leave the file-grain scans unbounded for now, and revisit when a `scope=repo` run leaves less than 10 s under the 60 s tool timeout (40.9 s on 2026-12-08, so 19 s today). Option A (a time budget between the 18 `scan_*` calls of `call` in `src/librarian/tools/doctor.rs`) was scouted and not started. What A needs, so the next session need not scout again: a table from each scan to the checks it emits (not derivable by a script: `Check` comes from a macro and the scans name their checks through helpers); a skipped scan must leave `by_check`, which seeds every check at 0, and be named in `summary.not_run` with scope `all`, because a zero must never mean "did not run"; a test that fails when a scan is missing from the table; the budget can only be tested between scans, so the overshoot is the longest scan (about 6 s). Status stays `landed`: the planning half is fixed, the scans are the open half.

## Now

Checked 2026-12-13 at `76449a978`. The plan half is fixed: `e5272376f` (an ancestor of HEAD) runs the git reads of `plan_members` at once, each in `spawn_blocking`, under the fan-out deadline; a member git has not answered for is `Late` and named pending in `summary.served` (`read_derived_checks` passes one `deadline` to `plan_members` and `read_members`).

The scan half is not: `src/librarian/tools/doctor.rs` runs the file-grain scans after `read_derived_checks` with no deadline (grep of `timeout`, `Instant::now`, `budget` finds none around them), and `doctor` is still not exempt from the 60 s server timeout.

Measured now, release binary, this machine under other sessions' load: `codescout call librarian '{"action":"doctor","scope":"repo"}'` on 11 worktrees, 12 of 14 members served from a derived index, 2 not opted in, nothing in `not_run`: 15.4 s and 11.7 s, 4.16 MB of report. The 2026-12-01 figure was 39.3 s on 36 checkouts with 6 derived. That is about 1 s per derived member, so 36 derived members would be near 36 to 40 s, under the 60 s guard; this is an extrapolation, not a run. Left: the 15 scans have no bound of their own; a run with most of 36 checkouts opted in was not done. Keep this entry landed until one of those is settled.

## Timing — 2026-12-26

Build `9a374b623`, 10 members, 8 of them derived, `not_run` empty, load average 7 to 10: 45.5 s for the first run and 16.9 s for the second, 2.12 MB of report. The margin under the 60 s tool timeout was 14.5 s in the slow run, so the condition of the decision of 2026-12-08 (less than 10 s) is not met. The scans still have no bound, so the defect in the title is not removed and the entry stays landed.
