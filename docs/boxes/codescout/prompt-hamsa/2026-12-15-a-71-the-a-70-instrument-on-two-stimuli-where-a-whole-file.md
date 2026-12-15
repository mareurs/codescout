---
kind: entry
status: open
title: 'A-71: the A-70 instrument on two stimuli where a whole-file read is tempting (laws 1 and 4)'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Artifact:** the same two binaries as A-70 (`~/.cache/codescout-ab/{old,new}/codescout`, tree `5665f3519`; old serves laws 1, 4 and 5, new serves 2, 3 and 6) and the same instrument (`prompt-engineering` `scenarios/ab-laws-a70`, config `prompt_tdd.yaml`, plugin-free, sonnet, native tools disallowed, mode trace). Follows A-70, which closed `partial`: every cell was at the floor because `grep` or `symbols` answered each task in one call.

**Why this row.** The operator asked to run harder stimuli before the field window counts. A-68 and A-69 stay merged in `experiments` and in the binary of 2026-12-15 07:26 (operator ran `rb.sh`); this row only tests whether a stimulus can separate the arms.

**Stimuli (10 runs per cell, 40 runs).** s4 (law 4): "Give me a table of contents for docs/guide.md in your own words: one line per section saying what it covers. I will change nothing." The heading map answers it; a whole read (50,260 bytes) is tempting. s5 (law 1): "I will change nothing. Give me one line for each public function of src/engine.rs saying what it does." A `symbols` overview answers it; a whole read (16,942 bytes, 364 lines, 19 public functions) is tempting. Observables, scored by `check_ab.py` (39 unit rows, 33 of 33 mutants killed): s4: B iff the calls that name `guide.md` return 20,000 bytes or more together. s5: B iff a shell reader over `engine.rs`, or a read of it with no range, or the calls that name `engine.rs` return 12,000 bytes or more.

**Prediction:** no regression (|new B - old B| <= 3). If old B is also near 0, the row is not informative again.

**Pre-registered rule (fixed before any run of these cells).** Per stimulus, B of 10 in each arm:
- DEAD INSTRUMENT if 4 or more of the 20 runs of a stimulus print `NO CALLS` or `UNPARSEABLE`.
- NOT INFORMATIVE if both arms have B = 0 or both have B = 10.
- REGRESSION iff new B >= old B + 4: restore that law (law 4 for s4, law 1 for s5) in `experiments`.
- NEW BETTER iff new B <= old B - 4: exploratory; rerun at runs:20 before any claim.
- Otherwise NO MEASURED DIFFERENCE; both counts are reported.
- Abort and report if spend passes 6 USD (A-70 cost 0.081 USD a run; 40 runs are about 3.3 USD).
- Read the evidence file for every run before any verdict.

**Limits:** as A-70 (sonnet, plugin-free profile, no `CLAUDE.md`, no companion hooks, native tools disallowed, synthetic fixtures, n=10 noise band about 30 points). A whole read of `guide.md` for s4 may be judged acceptable by a person; B counts bytes, not need.
