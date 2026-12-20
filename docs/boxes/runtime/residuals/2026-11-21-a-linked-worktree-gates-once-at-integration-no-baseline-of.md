---
kind: entry
status: superseded
title: 'A linked worktree gates once, at integration: no baseline of integration-gate reds exists, so count them before keeping, extending or reverting it'
anchors:
- docs/conventions/gate-ordering.md sha256:6a8c91f80c8e59438e95ef9027f831fbb678c50d17e12fc96af7b6bca02dfcf5
closed: 2026-12-20
created: 2026-11-21
direction: box
entry_kind: decision
log:
- '2026-11-21 open created codescout:b6cd198c-8280-4006-a34f-b121939c5779'
- '2026-11-22 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-26 open confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 open confirmed codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
- '2026-12-20 open -> superseded codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: operator decision 2026-11-21, f7852c214 and ac236872e
status_since: 2026-12-20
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

**Count, 2026-11-23** (`python3 -I scripts/gate_runs.py --kind linked`, 72 runs in the log). Integration candidates (first run, behind 0, ahead above 0): 9, of them 4 red and 5 green. Five are from one session's branches: `cecf7431d` green, `29e53fa14` and `1b7261c47` red, `4ec86da51` red, `50594754d` green. Four are peers' runs: `d3f1f1307` green, `222873f7c` red, `03ccd3bc6` green, `adb0abc58` green. The rerun of `222873f7c` is not counted.

**Causes of the three reds of that session, read from their gate output.**

- `29e53fa14`: LEAN=100 is one test, `prompts::tests::reader_docs_contain_no_retired_call_forms`, red by a peer's memory line (`.codescout/memories/artifact-identity-state.md:146`, from `812174f45`, repaired by `7cc671c1d`). DEFAULT=101 is `No space left on device`: the RAM tier was full, a red of the machine.
- `1b7261c47`: the same single test in both lanes, the same cause.
- `4ec86da51`: the Python lane only, `tests/test_box_frictions_schema.py::test_the_readme_declares_the_inbox_tier`, red by the peer commit `ccc0c4782` (the frictions readme says `commit: batched`, the test said `new-entries`), repaired by `64ca5c467`.

None of the three is a defect of the branch under test: two are a peer's defect on `experiments`, one is the machine. The gate found nothing in those branches. It did not read the cause of the red of the peer's run `222873f7c`.

**Step 5 of `docs/RELEASE.md` was not followed three times on 2026-11-23.** The step asks for a new gate run when the delta touches code. Each time the branch was rebased after its gate and merged on targeted tests, after the operator was told the gate had not rerun on the final tip and gave the word.

- `box-timeline-chain`: the rebase took in about 30 Rust files of peers; 73 targeted tests ran, no gate.
- `box-refusal-fields`: the delta was one test file, `tests/test_box_frictions_schema.py`; that file ran alone.
- `box-timeline-collapse`: the first rebase took in four Rust files of peers (109 targeted tests ran); the second took in `scripts/gate.sh` and `tests/gate-slot.sh` with no test run.

The log holds no rerun of those heads. A gate of `experiments` at `5654565d2`, run afterwards on a clean detached worktree (two runs on that tree), shows what they could have hidden: Python (2,672 tests), fmt, clippy and the lean lane were green in both runs. The default lane was red twice, for two different reasons: the first run died at the link step with the RAM tier at 100% (the linker text was not read, so the cause is likely the machine and not shown), and the second run failed `server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot`, an open flake of the bugs box that passed 11 of 11 alone. No deterministic red came from the three merges. Two runs on one tree do not prove they were harmless.

**Still owed:** the cause of the red of `222873f7c`, and the decision at ten counted integrations or on 2026-12-21, whichever comes first. The count is 9 of 10.

2026-12-13: the revisit threshold is met on the count (143 integration candidates against the ten of the rule), so the keep/extend/revert decision was due. The operator decided: keep the rule as it is (a linked worktree gates once, at integration). The entry stays open.

Read with `python3 -I scripts/gate_runs.py --kind linked` (282 runs): first runs that are integration candidates 143, red 48 (34%). Since 2026-12-08, the day the `failed` field landed (`a9c0a73c7`), 15 candidates and 1 red (`4b60518da`: LEAN=100 and DEFAULT=100, no names, because it ran before the field existed). Before that day: 128 candidates, 47 red. The log gives no cause for the 48 reds (names exist only from 2026-12-08). Not read: the cause of any of the 48.


## Reaffirmed

2026-11-23: Re-read after the anchor docs/conventions/gate-ordering.md changed in b5415a8c1 (2026-11-23). That commit adds one section, "Name what failed: the GATE FAILURES block" (8 lines added, none removed), which describes how gate.sh prints the names of a red lane. The decision rests on the section "A linked worktree gates once, at integration", its cost figures and its instrument (gate_runs.py and the result line of the pool log); none of them changed, and the result line that the counting reads is still printed. The decision holds. The count owed in the Now section is still open.

2026-11-27: 2026-11-27, operator ruling: keep. A linked worktree gates once, at integration. The count is 59 integration candidates, 16 red (27%), median gate 10.4 min (`python3 -I scripts/gate_runs.py --kind linked`, 161 runs). Lanes of the 16 reds, one red may fail several: lean 9, default 11, clippy 5, python 2. The causes of these reds are not read: the pool log keeps lane exits, not gate output, so the count is a rate and not a catch list; the three causes read on 2026-11-23 were a peer's defect twice and a full RAM tier once. No per-commit gate baseline exists, so this ruling does not show that a gate per commit would catch less or more. It rests on cost: a gate per commit in a worktree costs about 10 minutes each time. Open point for a later look: 9 of 16 reds fail the lean lane, and targeted tests in a worktree run with default features, so a lean-only red is invisible until integration. Revisit if the red rate rises or a lean red costs a rebase.

**Count, 2026-12-08** (`python3 -I scripts/gate_runs.py --kind linked`, 265 runs). Integration candidates (first run, behind 0, ahead above 0): 130, of them 48 red (37%). Split at the ruling of 2026-11-27: before it, 50 candidates and 15 red (30%); since it, 80 candidates and 33 red (41%). The ruling named "revisit if the red rate rises"; the rate is higher than the 27% it recorded. The log keeps lane exits, not gate output, so the causes of these reds are not read, and a red of a peer's defect or of a full disk counts the same as a red of the branch. Not done: the lane split of the new reds, and the cause of any of them. The first-run-per-head counting may count one branch several times. The decision is the operator's, and I changed nothing.

**Causes, read 2026-12-08 (weak coverage).** `gate.sh` prints a `GATE FAILURES (names only…)` block for a red lane, but the pool log keeps none of it. I scanned the 584 transcripts of the Claude profiles that changed since 2026-11-27 for that block: 7 blocks survive, against 33 red candidates in that period, so 26 or more have no recorded cause. The 7 blocks name 3 failures: `prompts::tests::claude_md_stays_within_its_byte_budget`, `committed_paths::no_tracked_script_hardcodes_a_personal_home_path` and `librarian::tools::append_entry::taxonomy_recipes::every_taxonomy_append_entry_recipe_is_one_the_code_accepts`. All three test the state of the shared tree, not of the branch, which fits the earlier reading that peers' defects cause many reds; I did not tie any block to a run in the pool log, so this is a pattern, not a count. Consequence: the rate of 41% cannot be split into branch defects, peer defects and machine reds from the data kept today. **Proposal for the operator:** make `gate.sh` write the failing test names, which it already computes for the `GATE FAILURES` block, into the `result` line of the pool log, so that `gate_runs.py` can print them. Without it, the revisit condition "the red rate rises" has a number but no meaning.

**Instrument change, 2026-12-08 (a9c0a73c7, merged on experiments, not pushed).** The `result` line of the pool log now ends with a `failed` field: the first five names per red lane (lean and default, with their doctests), as `gate_failure_digest` prints them, cut at 1200 characters; `gate_runs.py` prints it after a red row. Runs written before this change have no names, so the 130 candidates counted above stay without a cause. Python, fmt and clippy reds get no name. Verified: gate on the rebased branch green (LEAN, DEFAULT, CLIPPY, FMT exit 0, Python light lane green), `tests/gate-slot.sh` 678 passed (AB5, AB6 new), 51 Python tests passed. After about ten new integrations, read the reds with `python3 -I scripts/gate_runs.py --kind linked` and write the causes here.

## Closed

**Superseded by:** [[2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]]
