---
kind: entry
status: open
title: 'A linked worktree gates once, at integration: no baseline of integration-gate reds exists, so count them before keeping, extending or reverting it'
anchors:
- docs/conventions/gate-ordering.md sha256:74364e4ab92cbcf64e6829b5bece07fc5ba9c4129393a82e1b93dcbd955f7985
created: 2026-11-21
direction: box
entry_kind: decision
log:
- '2026-11-21 open created codescout:b6cd198c-8280-4006-a34f-b121939c5779'
- '2026-11-22 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: operator decision 2026-11-21, f7852c214 and ac236872e
status_since: 2026-11-23
---

**Decision, operator 2026-11-21, "for now".** A linked worktree commits on the targeted tests (`scripts/with-slot.sh cargo test`). It runs the full gate once, at integration, on the branch rebased onto the current `experiments` tip, before `git merge --ff-only`. The shared checkout is unchanged. Landed on `experiments` in `f7852c214` and `ac236872e`.

**Where the rule is written.** `CLAUDE.md` § Development Commands; `docs/RELEASE.md` § Commit Discipline and § Integrating a Branch into a Moving `experiments` (seven steps, the rebase first); `.codescout/system-prompt.md`; memory `development-commands`. What the decision gives up is in `docs/conventions/gate-ordering.md` § A linked worktree gates once, at integration.

**Reason.** One gate run takes 9 to 11 minutes (`docs/RELEASE.md`).

**What is not known.** No rate of reds at the integration gate was measured before the change. Without it, neither "the change costs more than it saved" nor the opposite can be shown.

**What to count, for each integration after `f7852c214`:**

- the result of the first integration gate, and which lane failed if one did;
- what each red caught: lean lane, long clippy form, workspace member, whole-repo guard, doctest, fmt or Python light lane;
- how many times the tip moved and the gate ran again.

**Instrument, landed in `1c5356876`.** `gate.sh` appends one `result` line per finished run to the pool log (`~/.local/state/codescout/gate-pool.log`): lane exits, seconds per lane, checkout kind (`main` or `linked`), `head`, `tier`. `python3 -I scripts/gate_runs.py --kind linked` prints a row per run, the first runs of each (checkout, head), and how many of them were red. Read the count with it; do not rebuild it by hand.

**Blind spots of the instrument.** It cannot tell a red of the code from a red of the machine: a full disk gives exit 100 like a failing assertion (one of the five reds in the ECC evidence of 2026-11-09 and 2026-11-10 was `Disk quota exceeded`). Read the gate output of each red, and write the cause in this entry. It counts finished runs only, so a gate killed before its summary leaves no line and the count is a lower bound. It reads one machine and one log, and the log is off with `CODESCOUT_GATE_POOL_LOG=off`. The five lanes have no count from before the change; the comparison is with the cost.

**Cost, measured from the same log on 2026-11-21 (one day, 09:26 to 19:23).** `gate.sh`: 19 runs in the main checkout, median 9.2 min; 15 runs in six linked worktrees, median 8.9 min, about 137 minutes in total. Targeted `with-slot.sh` runs in linked worktrees: 475, median 1.3 min. The durations include the load of concurrent sessions.

**Not yet tested.** The seven integration steps are written, not exercised. The first integration under them also tests the loop where the tip moves between the gate and the merge.

**Count, 2026-11-22** (read with `python3 -I scripts/gate_runs.py --kind linked`). The log holds nine finished runs, the first from 2026-11-21 19:44; the one-day cost figures above (19 and 15 runs) cannot be reproduced from it. Four are first integration gates of a linked worktree: all four green, no lane red, 11.3, 9.6, 9.8 and 9.1 minutes (median 9.7). That is 4 of the 10 the revisit rule names; the 30-day flag falls on 2026-12-21. The three reds in the log are runs of the main checkout (lean, default, fmt), not integrations: they ran in the shared checkout, where peers' uncommitted files count (the message of `b45012d73` names two failing key-space tests in a peer's uncommitted files and a first LEAN red it could not explain), and this entry has read the cause of none of the three. **What the log does not show:** the integration of `fix/box-templates-text-20261121` was rebased three times after its gate (docs commits, then peers' code commits, among them `065467bbb` in `run_verb.rs` and `tests/cli_box.rs`), and the gate was not rerun; only `cargo test --test cli_box` ran on the rebased head, and the log records 0 reruns. That departed from step 5 of `docs/RELEASE.md`, which says a delta that touches code (here `src` and `tests`) means rebase and run the gate again; the rule already covers this case, and it was not followed. After the merge, two full gates ran on trees that contain that integration (`67f1e6f3a` on `b45012d73`, `1e35fbe76` on `aeda2362c`): LEAN and DEFAULT exit 0 in both. That shows no harm from this one skipped rerun; it does not show that step 5 is unneeded. Because no integration gate was red, no cause is written.

**Revisit.** Decide to keep, extend or revert after ten counted integrations or after 30 days, whichever comes first. The number ten is a guess, not a measurement. Only the 30 days has a prompt: the collection marks an open entry stale after 30 days, and the hot view shows the flag. Nothing counts integrations. When the flag shows, or when you integrate a branch, run `python3 -I scripts/gate_runs.py --kind linked` and compare its count of first runs with ten. The entry stays `open`: the decision waits for nothing, so `blocked` with `revisit_by` does not fit.

## Now

2026-11-23: `gate.sh` writes `base`, `behind` and `ahead` on the result line (position of HEAD against `experiments`, read before the lanes run), and `gate_runs.py` prints a position per row and counts integration candidates (first run, behind 0, ahead above 0). Read the count with `python3 -I scripts/gate_runs.py --kind linked`. Lines written before this change have no position and count as "no position recorded".

Why: the log of 2026-11-22 held 49 runs, 42 of them first runs of a linked checkout and 17 of those red, but sessions gate a linked worktree before they rebase it, so "first run" is not "integration gate". The count of four green integrations above was read without that split and must be redone once lines with a position exist.

Still owed: the cause of each red, read from its gate output, and the count of ten integrations or 2026-12-21, whichever comes first.

## Reaffirmed

2026-11-23: Re-read after the anchor docs/conventions/gate-ordering.md changed in b5415a8c1 (2026-11-23). That commit adds one section, "Name what failed: the GATE FAILURES block" (8 lines added, none removed), which describes how gate.sh prints the names of a red lane. The decision rests on the section "A linked worktree gates once, at integration", its cost figures and its instrument (gate_runs.py and the result line of the pool log); none of them changed, and the result line that the counting reads is still printed. The decision holds. The count owed in the Now section is still open.
