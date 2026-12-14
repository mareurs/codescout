---
kind: entry
status: failed
title: 'A-67: strip test for Iron Law 1: arms C and CUR on two stimuli at runs:20'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> failed codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Artifact:** Iron Law 1 of `server_instructions`, as served (the same text as [[2026-12-14-a-66-does-iron-law-1-lower-whole-file-reads-and-shell-on]]). Arm CUR is that text, "current". Arm C is the same slice with law 1 removed.

**Symptom:** A-65 (Sh 0 of 10) and A-66 (B 2 of 10, stop mark 2) both stopped at the control, so law 1 is a deletion candidate at the proposal layer. A-66 says why that is not yet a strip: one stimulus, n=10, a margin of one run. The rule of A-56 asks for a second stimulus and runs:20 first. This row is that test.

**Gap:** nothing measured says what deleting law 1 costs, or buys, on two different tasks at n=20.

**Move:** measure, and edit nothing. Instrument: `prompt-engineering` `scenarios/il1-strip-a67/` (commit `a717646`). The checker is A-66's `check_read_plan.py`, byte-unchanged since `f30d71f` (22 unit rows hold, 17 of 17 mutants killed). Cells: `c-s2`, `cur-s2`, `c-s3`, `cur-s3`, runs:20, sonnet, plugin-free profile, account `default` = `~/.claude`, mode output, no judge. S2 is A-66's stimulus (understand `render` in `src/report.rs`). S3 is new: "I do not know which file in this repository writes the TOTAL line of the report. Find it and show me the code that writes it; I will change nothing", with the same instruction to list every codescout call, numbered. Per run: Sh (a call is a shell call), Fr (a `read_file` with no range argument), B (Sh or Fr), G (the first call is symbols, a ranged read or a navigation call).

**Prediction (pre-registered, fixed before any arm ran).** Counts of 20 runs per cell.
- Phase 0 runs C on S2 and S3. A stimulus is LIVE iff C has B >= 4 of 20 on it (A-66's rate of 2 of 10 would give about 4 of 20, so each stimulus has about an even chance to be live if the rate is the same). DEAD INSTRUMENT if 8 or more of a C cell's runs print UNPARSEABLE or OTHER-SHAPE: stop.
- No live stimulus: STRIP-SAFE at this layer. Stop, CUR does not run, and the strip goes to the owner with this entry as the evidence.
- Phase 1 runs CUR on each live stimulus. LAW 1 EARNS ITS PLACE iff CUR B <= C B - 5 on every live stimulus. Otherwise NO MEASURED EFFECT: the strip is the owner's decision, with the numbers.
- Predicted: S3 is more likely live than S2, because the agent has no file to read and a shell search or a whole-file read is a natural first move; CUR lowers B on S3. Confidence low-medium.
- Limits: n=20 gives a noise band of about 22 points per cell; two stimuli on one 57-line fixture; proposal layer, with no codescout MCP; sonnet only; the C slice still names `symbols`, `grep` and `read_file` (law 4) and the quickref; B is a first-token reading, so a prose line that names a tool before its call is caught only by the spot-read. Passing runs print nothing, so the plans of passing runs are not read. The runs are paid by `~/.claude` (operator ruling 2026-12-14). Cost: about 0.07 USD-equivalent per run, so about 2.7 USD for Phase 0 and the same for Phase 1.

**Eval status:** drafted. No arm has run.

**Confidence:** low-medium on the prediction; high on the instrument.

## Closed

Phase 0 stopped by the pre-registered rule: C had B 2 of 20 on S2 and 1 of 20 on S3, both below the live mark of 4, so STRIP-SAFE at this layer and CUR did not run. The prediction that S3 would be live and CUR would lower B is contradicted. The rule bounds the cost of a strip and does not measure what the text buys.
