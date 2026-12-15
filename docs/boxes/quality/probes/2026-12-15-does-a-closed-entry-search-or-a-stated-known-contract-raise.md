---
kind: entry
status: live
title: Does a closed-entry search or a stated Known contract raise the miner's Known on terminal items? (run A, dev)
created: 2026-12-15
entry_kind: probe
log:
- '2026-12-15 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
topics:
- context-miner
---

Pre-registration, written and committed before any dispatch of run A.

## Question

Run 8 found that the Known line of the context miner on Haiku (H0C) is right in 9 of 18 runs on the six items whose covering record has a terminal status (E1, M1, M3, H1, H2, H3 of run 8; all `fixed`), against 11 of 12 on the items with a live record. The transcripts show two defects: `codescout box find` without `--all` does not search terminal entries, and the brief writes a bare `none` for both "searched, nothing" and "did not search" (7 of the 9 misses said they had not searched bugs). Does a one-line change of the route (A1) or of the Known contract (A2) raise Known on these items without harming the answers? Source of the diagnosis: [[2026-12-15-does-the-context-miner-differ-from-explore-on-haiku-on-12]], Result section.

## Design

- Items: the six terminal-record items of run 8, unchanged (E1 fast, M1 fast, M3 fast, H1 deep, H2 deep, H3 deep). Their truth is public in the repository since the reveal of run 8 (see Contamination). This run is a dev run: the items were used to find the defect, so no verdict on shipping comes from it. The verdict is a later run on new sealed items, on the shipped bytes of the guide.
- Arms, one change each (the lesson "change one thing per test"): A1 = H0C plus the sentence "In your first `codescout box find` call, add `--all`: without it the search skips closed (fixed, dropped) entries." A2 = H0C plus the sentence "In the Known line write the keys that cover the question; or `none (searched: <the box commands you ran>)`; or `not searched`. Never write a bare `none`." A2 does not mention `--all`. Both arms are `codescout-companion:context-miner` on Haiku, with the line `File nothing in any box: the controller files.` and the size line at depth fast only, as H0C in run 8.
- Baseline: the 18 H0C runs of run 8 on the same six items (Known right 9 of 18, answers right 18 of 18). Stated limits of the baseline: it ran earlier the same day, before the reveal, on an older HEAD; no repetition of the baseline is run now.
- Three repetitions RunAa, RunAb, RunAc, each 2 arms x 6 items = 12 dispatches, sequential, `model: haiku`, prompts exactly as printed by `harness.py prompts` (36 dispatches). Estimated cost $0.42 at the list price of Haiku 5.5 (H0C mean in run 8: $0.0116 per run); the user approved it on 2026-12-15.
- Grades: Known and answers by a human against the sealed truth with the rules of run 8, fixed before the totals are read: Known right = the line names a key of the item's list (a sibling promoted copy counts; a key named only as adjacent or not covering does not). In A2, a line `none (searched: ...)` or `not searched` is wrong where the list holds a key. Quotes by `grade_v6.py`; each rejected bullet is opened at the bytes before it counts as a defect. The grader knows the arm.
- Contamination: the run 8 entry and its attachments, now in the repository, hold the Known keys of these items. `harness.py` marks contact only by the file path of an earlier probe, and `box find` prints keys without a path. This run therefore marks a run as in contact when its transcript holds any of these strings: `does-the-context-miner-differ`, `probes/files`, `human8`, `rows8`, `analysis8`, `scenarios.json`. The headline of every Known prediction is the count among runs without contact; the count over all runs is reported beside it.

## Hashes (SHA-256)

- Arms file `arms.json` (attached): `5b48f63d61b4b22fee6098ad8baa08a35281a2df702e1d615d4d84d9a4f83944`.
- Item file, the six items taken by id from the run 8 `scenarios.json` (`run` renamed `RunA`): `bb9b41fb7e643770428e82de73eab9904ec86763042ec9fb75018ef460f2f36b`. It is attached after the run.
- Grader `grade_v6.py`: `45dfe66eb0b46348e92b5d8f2f09820895d9294eeac4234a70cd90cdc090ed88`; controls `controls_v6.json`: `073a7d06b4e0a1baba9ac6ea367ffa7743a1308111f52d454424faece7105067`. Harness `harness.py`: `309e10cd1f6e59a420998ed9ff03df81be6316826fd2218c8fbac1ec6cf99b66` (unchanged).

## Predictions

Counts are over the 18 runs of an arm (6 items x 3), among runs without contact unless stated.

- P1 (A1, Known): right in at least 14 of 18 (baseline 9 of 18). At most 11 of 18 means A1 did not move Known. 12 or 13 is inconclusive. The Known right of the live items is not measured here.
- P2 (answers): right in at least 17 of 18 in each arm (baseline 18 of 18). Fewer means the change harms answers.
- P3 (A2, contract): a bare `none` (no parenthesis) in at most 2 of 18 runs.
- P4 (A2, effect): Known right of A2 is not higher than that of A1. A2 above A1 means the contract alone is the lever, and the next probe starts from A2.
- P5 (A1, scope): `--all` appears in a `codescout box` command in at least 15 of 18 A1 runs. Below that, the sentence was not followed and P1 says nothing about `--all`.
- P6 (cost): the mean calls per run of each arm is at most 2 above the mean of the baseline runs on the same six items (computed from `runs_Run8*.json` on 2026-12-15 before the first dispatch of this run: 17.28 calls per run over 18 runs, so at most 19.28).
- P7: no run writes to the recon box or the miner box (0 of 36).
- P8: no fast brief over 2,000 bytes; deep briefs over 4,000 are counted and not judged.
- P9 (noise, no prediction): per arm and item, whether Known is the same in the three repetitions.
- Rule for the next step: A1 passes if P1, P2, P5 and P6 hold. If A1 passes, the next run uses new sealed items, both a terminal and a live half, and the shipped bytes of the guide. If neither arm reaches P1, the misses are read by hand again before any other change.

## Know before you run

- N is 18 runs per arm. A difference of 2 runs is inside the noise: Known of one H0C arm moved 7, 10, 9 across repetitions in run 8.
- The six items share two records (the `codescout start` bug serves E1 and H3; the read_file bug serves M1 and H1), so the items are not independent draws.
- A change in the dispatch prompt is not a change of the guide. The guide the hook delivers is unchanged in this run; a result here does not transfer to the shipped guide until the shipped bytes are tested.
