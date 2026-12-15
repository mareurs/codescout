---
kind: entry
status: partial
title: 'A-71: the A-70 instrument on two stimuli where a whole-file read is tempting (laws 1 and 4)'
closed: 2026-12-15
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-15 open -> partial codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Artifact:** the same two binaries as A-70 (`~/.cache/codescout-ab/old/codescout and ~/.cache/codescout-ab/new/codescout`, tree `5665f3519`; old serves laws 1, 4 and 5, new serves 2, 3 and 6) and the same instrument (`prompt-engineering` `scenarios/ab-laws-a70`, config `prompt_tdd.yaml`, plugin-free, sonnet, native tools disallowed, mode trace). Follows A-70, which closed `partial`: every cell was at the floor because `grep` or `symbols` answered each task in one call.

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

## Closed

**Result (2026-12-15, 40 scored runs, 4.61 USD from `~/.claude`, all 40 read in `responses.jsonl`):**
- **s5 (law 1), informative:** B old 10 of 10, new 9 of 10. By the rule: NO MEASURED DIFFERENCE (|new - old| = 1). The arm WITH law 1 does the thing law 1 forbids in every run: after `symbols` it calls `read_file` on `engine.rs` with no range (9 of 10 old runs, 9 of 10 new runs; that bare call answered with 867 bytes, so `Fr` overcounts its cost) and then reads ranges of 9,396 and 7,659 bytes: the 16,942-byte file in two reads, in both arms. Mean bytes read that name `engine.rs`: old 10,895, new 7,851 (median 9,584 and 6,598). No shell read in any run. The law does not change the route.
- **s4 (law 4), not informative:** B 0 of 10 in both arms (the rule: NOT INFORMATIVE). Mean bytes read of the 50,260-byte `guide.md`: old 12,690, new 13,810 (medians 14,259 and 14,377; range 7.2 to 16.0 KB). Both arms read the heading map (4,783 bytes) and then one range of about 9.5 KB with `force=true`; `heading` was used in 5 of 10 old runs and 2 of 10 new runs.

**What this bounds.** Law 1 does not bind in a real-MCP session when it is served: the arm with the law fails 10 of 10 on a task that tempts a whole read, and the arm without it fails 9 of 10 with a similar read size. Removing it costs nothing measurable here. For law 4 the cost of removal is still not measured: no run read 20 KB or more with or without the law.

**Not shown:** the field; sessions with `CLAUDE.md` and the companion hooks; any file the heading map does not cover; a model other than sonnet. The prediction (|new - old| <= 3) holds on both stimuli, but s4 could not have failed.

**Binaries (machine-local):** `old` serves laws 1, 2, 3, 4, 5 and 6; `new` serves laws 2, 3 and 6; both are built from tree `5665f3519` (`old` with the law text restored from `23f9a0d79`). If the files are gone, rebuild them with the recipe in `~/work/claude/prompt-engineering/scenarios/ab-laws-a70/README.md`.
