---
kind: entry
status: failed
title: 'A-68: remove Iron Law 1 from the served slice for a measured trial; restore it if the field shows a regression'
closed: 2026-12-30
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-30 open -> failed codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md`, served as Iron Law 1 (`1. NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies. Line-range read_file is right for imports/glue.`). Text change: `62ae04ba7` on branch `chore/law1-lean`, 2026-12-15. Merged to `experiments`: 2026-12-15 (operator word), the hash is the one on `experiments`. Released: not yet.

**Operator request (2026-12-15):** relax the rules that the evidence does not support, note the moment, measure after, and keep the prompt surface lean. Chosen form: delete law 1 whole; laws 2 to 6 keep their numbers, because the IL-n labels sit in code and refusal texts. The list under `## Iron Laws` now starts at 2.

**Why law 1:** the proposal-layer arms found no failure that the law fixes. C (the slice without law 1) planned a shell read in 0 of 60 plans (A-65, A-66, A-67) and a whole-file read in 5 of 50 plans to read code (10%). In the field the law is present and 22% of main sessions still read source by shell (38% of source-read calls). The law has no measured effect on the shell route, and it costs 153 of 1,314 bytes of the 2,048-character client channel.

**Risks, stated before the trial:**
- A-1 (`held`) added the exemption sentence because an absolute NEVER made agents avoid `read_file` for imports (3/10 against 9/10). No arm tested a slice with no law 1 in the field; C tested it only at the proposal layer.
- `8ba5da906` (shell reads of source deliver anchored context) ships in the same release and moves the shell share in the same direction. The shell share cannot give a verdict. Read `whole` and `symbols`.
- The saved 153 bytes changed three tests that were calibrated to the longer slice (the laws test pins `2. NEVER`; the hostile status of the channel test carries 40 repeats; the long-path case of the worktree-banner test carries 6 session directories). The test edits keep the intent of each test.

**Instrument:** `scripts/probe_law1_field_use.py` (commit `ce6dc085a`), main-session transcripts of this repository, all profiles, calls deduplicated by `tool_use` id. Routes: `shell` (`sed -n`, `cat`, `head`, `tail`, `awk` over a source file), `whole` (`read_file` or `Read` of source with no range), `range`, `symbols`.

**Baseline (before the change), 2026-11-27 to 2026-12-14:** 472 main sessions, 4,357 source-read calls. Share of calls: shell 38.1%, whole 1.9%, range 34.2%, symbols 25.8%. Sub-windows, for noise: whole 3.4%, 0.8%, 0.8%; symbols 31%, 24%, 20%; shell 32%, 40%, 44%. These counts do not match the 60 of 197 sessions in the spec of `8ba5da906`: that count used another session filter, and this probe was not tuned to reproduce it.

**Prediction:** no regression. `whole` stays near 2% of source-read calls and `symbols` keeps a quarter of them. No gain is claimed except the 153 bytes.

**Pre-registered rule (fixed before the change shipped).** Window: from the release date that carries `62ae04ba7`, at least 14 days and at least 1,000 source-read calls. Run the probe on that window and on the baseline window.
- RESTORE (revert `62ae04ba7`'s fragment and golden) iff `whole` share is 6% or more (three times the baseline) or `symbols` share is 15% or less (below the lowest sub-window).
- Otherwise HOLDS: law 1 stays out and the 153 bytes stay saved.
- The `shell` share is reported with no verdict.
- Limits: the sessions are those of the people who build codescout; a share is a rate over heavy sessions, not a per-agent truth; short windows swing (the baseline sub-windows differ by 3 times on `whole`); a model change in the window confounds the result.

**Note 2026-12-15 (marker, A-70 and A-71).** The operator ran `rb.sh` by hand at 07:26 local (05:26 UTC): `~/.cargo/bin/codescout` is `a42b425bf` and serves the prompt without law 1. This is a local build, not a public release, but it opens the field window for the sessions of this machine; a session opened before 07:26 keeps the old prompt. Start the probe at `--since 2026-12-16` to leave out the mixed day, and keep the A-68 rule (14 days, 1,000 source-read calls): first verdict 2026-12-30 or later. The `Released: not yet` line above means no public release.
A real-MCP A/B (A-70, A-71; two binaries off one tree, 100 runs, 9.5 USD) found no cost of the removal: on a task that tempts a whole read (s5, `engine.rs`), the arm WITH law 1 made the forbidden bare read in 10 of 10 runs and the arm without it in 9 of 10, with similar bytes; no shell read in either. Law 1 does not bind when served. That does not show the field cost.

**Note 2026-12-25 (interim reading, no verdict).** `python3 -I scripts/probe_law1_field_use.py --since 2026-12-16`, day 10 of the 14 that the rule asks for, the last day partial. The rule above is unchanged and nothing is restored now; the verdict is due on 2026-12-30 or later.

| Route | Baseline (472 sessions, 4,357 calls) | Interim (24 sessions, 1,116 calls) |
|---|---|---|
| symbols | 25.8% | 9.2% |
| whole | 1.9% | 0.4% |
| range | 34.2% | 37.5% |
| shell (no verdict) | 38.1% | 52.8% |

- `symbols` is under the RESTORE line of 15%. If it holds at the verdict, the rule restores law 1.
- Read with care: only 10 of the 24 sessions used `symbols` at all. The share was already falling before the change (31%, 24%, 20% in the three sub-windows of the baseline). `8ba5da906` and A-69 are in the same window.

**Note 2026-12-30 (14-day field reading, stratified by sub-window and model).** Read at 2026-12-30T18:14Z with the probe unchanged. `--since 2026-11-27 --until 2026-12-14` gives the baseline above to the call. `--since 2026-12-16 --until 2026-12-30` is the trial; its last day is partial. Both gates are met: 14 full days (2026-12-16 to 2026-12-29) hold 2,462 calls, with the same verdict (symbols 4.8%, whole 0.4%).

**1. The literal rule on the pooled numbers says RESTORE**, on `symbols` (4.6%, line 15% or less). `whole` does not trigger it (0.4%, line 6% or more).

| Route | Baseline (472 sessions, 4,357 calls) | Trial (39 sessions, 2,580 calls) |
|---|---|---|
| symbols | 25.8% | 4.6% |
| whole | 1.9% | 0.4% |
| range | 34.2% | 19.1% |
| shell (no verdict) | 38.1% | 75.9% |

By sub-window of the trial:

| Days | Sessions | Calls | symbols | whole | range | shell | Calls by model |
|---|---|---|---|---|---|---|---|
| 12-16 to 12-21 | 21 | 1,008 | 10.0% | 0.5% | 40.4% | 49.1% | 5.5: 1,007; 5.6: 1 |
| 12-22 to 12-23 | 4 | 70 | 2.9% | 0.0% | 12.9% | 84.3% | 5.5: 1; 5.6: 69 |
| 12-24 to 12-30 | 16 | 1,502 | 1.1% | 0.3% | 5.2% | 93.4% | 5.6: 1,502 |

By `message.model` of the record that made the call (same files, deduplication and classes as the probe; sessions with at least one source read; a session that changed model counts in each):

| Window | Model | Sessions | Calls | symbols | whole | range | shell |
|---|---|---|---|---|---|---|---|
| Baseline | `claude-sonnet-5-5` | 148 | 3,006 | 21.0% | 0.7% | 38.3% | 40.1% |
| Baseline | `claude-opus-5-5` | 20 | 826 | 33.2% | 1.1% | 32.2% | 33.5% |
| Baseline | `claude-haiku-5-5` (all headless) | 114 | 293 | 69.3% | 0.0% | 18.4% | 12.3% |
| Baseline | `claude-fable-5-2` | 1 | 34 | 11.8% | 0.0% | 0.0% | 88.2% |
| Baseline | no model named (`<synthetic>`) | 2 | 198 | 7.1% | 27.8% | 9.1% | 56.1% |
| Trial | `claude-sonnet-5-5` | 13 | 750 | 10.1% | 0.5% | 36.0% | 53.3% |
| Trial | `claude-opus-5-5` | 6 | 258 | 9.7% | 0.4% | 53.1% | 36.8% |
| Trial | `claude-sonnet-5-6` | 2 | 41 | 2.4% | 0.0% | 0.0% | 97.6% |
| Trial | `claude-opus-5-6` | 14 | 1,531 | 1.1% | 0.3% | 5.7% | 92.9% |

Session concentration. All source reads of the trial are in interactive sessions, so the like-for-like baseline is the interactive Sonnet and Opus 5.5 sessions. The interval is a 95% bootstrap over sessions (10,000 draws):

| Group | Sessions with a read | Used `symbols` | symbols, pooled | Interval | Median of sessions with 10 or more reads | Largest session, share of calls | Pooled, leaving out any one session |
|---|---|---|---|---|---|---|---|
| Baseline, 5.5 interactive | 74 | 60 | 22.4% | 18.9 to 25.8 | 19.8% (60 sessions) | 7% | 21.4 to 23.1 |
| Trial, 5.5 | 17 | 9 | 10.0% | 7.0 to 13.7 | 7.7% (13 sessions) | 32% | 8.6 to 11.4 |
| Trial, 5.6 | 16 | 8 | 1.1% | 0.6 to 1.9 | 0.0% (13 sessions) | 33% | 0.9 to 1.4 |

**2. What explains the fall of `symbols`.**
- **The model change explains a part, not the verdict.** On 5.5 alone `symbols` falls from 22.4% to 10.0%, which is also under the 15% line. That stratum has 1,008 calls but only 6 full days, so it passes the call gate and not the day gate. The 5.6 calls take the pooled number from 10.0% down to 4.6%. The baseline has no 5.6 call, so this reading cannot say what 5.6 does with law 1 served.
- **An earlier decline is not excluded.** Inside the baseline window the interactive sessions are flat (21.0%, 24.6%, 20.1%); the 31% of its first third comes from headless runs (403 calls, 68.2% `symbols`). But before that window, with law 1 served, `symbols` on interactive 5.5 was already falling: 46.8% (11-03 to 11-08), 50.4% (11-09 to 11-14), 48.0% (11-15 to 11-20), 36.6% (11-21 to 11-26), then 22.4% in the baseline. It lost more than half with the law in place.
- **The `8ba5da906` shell shift is not excluded.** It is in the same build, and it also took `(never cat/sed/awk)` out of law 1. More shell in the denominator is not enough: on 5.5, `symbols` is 36.9% of the non-shell source reads before and 19.7% after, and 2.79 against 1.33 per 100 tool calls. But shell reads that replaced `symbols` calls would give the same picture.
- **A regression from the removal is possible, not proven, and the timing does not point to it.** The served laws agree with the design: law 1 is in the stored prompt text of the baseline's interactive sessions with a source read, and in none of the trial. On 12-15, the mixed day outside both windows, the four 5.5 sessions that only ever got the prompt without law 1 are at 30.2% (162 calls). By day the law-free 5.5 sessions then go 19.4%, 14.6%, 9.6%, 7.6%, 7.8%, 4.9% (12-16 to 12-21; 31 to 268 calls a day): a slide, not a step at the build. That build also carries `8ba5da906` and A-69, and the days have no control. A-71 found no route change from the law in a controlled run.
- **A text of the harness confounds the shell row and the 5.6 row.** In auto mode Claude Code tells the agent to read files with `cat`, `head` or `sed -n`. Calls made after that text in the transcript: 1,146 of 3,722 in the baseline (5.5 interactive), 339 of 1,008 in the trial on 5.5, 1,157 of 1,572 on 5.6. It does not explain the fall on 5.5: calls with no such text before them go from 19.6% to 12.1% `symbols`.
- **The form that law 1 forbids did not grow.** `whole` on 5.5 interactive is 0.8% before and 0.5% after; 5.6 is at 0.3%. The loss is in the form that the law teaches. The 1.9% of the baseline is mostly two sessions with no model named (55 of the 84 calls); without them it is 0.7%.

**Limits of the instrument, found in this reading.**
- The probe reads only sessions started in the main checkout. In the trial, 58 sessions started in a linked worktree hold 2,670 more source reads, all on 5.6: symbols 1.6%, whole 0.1%, range 12.2%, shell 86.1%. The baseline window has none. They are not in the tables above; with them the pooled `symbols` is 3.1%, the same verdict.
- The probe counts a shell read once per command segment, and the other routes once per call. Counted once per call, `symbols` on 5.5 is 24.7% before and 11.3% after, and 1.7% on 5.6: the same reading.

**3. Recommendation: RESTORE, because the rule says so and the cost is 153 bytes.** The pooled number and the 5.5 stratum are on the same side of the line, so the model change is no ground to set the rule aside. The evidence that the law caused the fall is weak, so do not expect the text to bring `symbols` back. After the restore, run the probe again on 5.6 sessions: 5.6 without the law is now measured (1.1%), and a share that stays near it would suggest that the law does not bind on 5.6. Only a controlled A/B on 5.6 can show it.

The entry stays `open`: the operator decides, and nothing is reverted here.

**Decision 2026-12-30 (operator): RESTORE, and measure.** Law 1 is served again since `ec7a0dc9f` (the three lines of law 1 as before `62ae04ba7`; laws 4 and 5 stay out, A-69). The navigation-guide line keeps its wording of the trial, because it names the same calls. The controlled A/B on Opus 5.6 is A-77 ([[2026-12-30-a-77-does-iron-law-1-move-opus-5-6-from-range-reads-to]]): 80 runs, NO MEASURED EFFECT (+0.016 on the share of `symbols`, mean of four tasks, 95% interval -0.042 to +0.073). So the restore follows the pre-registered rule and the operator's word, not a measured benefit, and the field share of `symbols` is not expected to come back because of it.

## Closed

The prediction (no regression) failed in the field: `symbols` fell to 4.6% of the source reads (5.5 alone: 10.0%), under the line of 15%. `whole` held. The cause is not shown to be the removal. By the rule and the word of the operator, law 1 is restored.

**Correction 2026-12-30 (the probe counts some writes as shell reads).** `cat > file.py <<E` writes a file, but the regex of `scripts/probe_law1_field_use.py` counts it as a shell read. In the reading of 2026-12-30 that is at least 284 of 2,580 trial calls (225 of them on 5.6) and 150 of 4,357 baseline calls. Without them `symbols` is 26.8% in the baseline and 5.2% in the trial; on interactive 5.5 it is 23.3% and 10.6%; on 5.6 it is 1.3%, and shell is 91.8%. The verdict is the same.
