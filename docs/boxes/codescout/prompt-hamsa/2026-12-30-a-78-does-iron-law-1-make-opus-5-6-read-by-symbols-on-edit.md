---
kind: entry
status: failed
title: 'A-78: does Iron Law 1 make Opus 5.6 read by symbols on edit tasks? The A-77 instrument on four edits with room'
closed: 2026-12-30
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> failed codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** Iron Law 1 in the served `server_instructions`, with the two binaries of A-77 ([[2026-12-30-a-77-does-iron-law-1-move-opus-5-6-from-range-reads-to]]): `law` serves it, `nolaw` does not, and nothing else differs.

**Why this row.** A-77 found no effect on the mean of four tasks, but on its one edit task 9 of 10 runs with the law used `symbols` and 4 of 10 without (p = 0.057, one of several secondary looks). On 2026-12-30 the operator kept law 1 for now and asked for an eval on edit tasks.

**Instrument (attached):** as A-77: `claude-opus-5-6`, real MCP server, native tools disallowed, the same field context in both arms. One correction in `score_ab.py`: `cat > file <<E` writes a file and is no longer a shell read, and the body of a heredoc is not read as commands. The scores of A-77 do not change with it.

**Tasks, chosen on a pilot without the law** (2 runs each, 14 runs, 3.79 USD, calls and patches read by hand). A task enters iff not all its pilot runs use `symbols`:
- in: e1 (t3 of A-77: a builder for the first wait), e2 (try again on HTTP 429, 0 of 2), e6 (refuse a blank text, 1 of 2), e8 (leave out blank chunks, 0 of 2).
- out: e3, e4, e5 (each names one small function) and e7 (names the type `LocalEmbedder`): 8 of 8 pilot runs use `symbols` with a body and no law, so the law has no room there.

So the row measures the law where it can still help, not the average edit.

**Pre-registered rule (fixed before any scored run).** 4 tasks, 2 arms, 9 runs each: 72 runs, random order. Primary measure: the part of the runs that call `symbols` at least once. Effect: with the law minus without it, averaged over the tasks. Test: permutation inside each task (20,000 draws).
- DEAD INSTRUMENT if more than 7 of the 72 runs are not valid.
- LAW BINDS iff the effect is +0.20 or more and p < 0.05.
- LAW HARMS iff the effect is -0.20 or less and p < 0.05.
- Otherwise NO MEASURED EFFECT; the interval is reported.
- If LAW BINDS, the benefit is a second question: BENEFIT iff the bytes of source read or the cost of a run falls by 10% or more with p < 0.05. Else BINDS WITH NO MEASURED BENEFIT.
- Reported with no verdict: the share of `symbols`, whole and shell reads, calls, the effect for each task, and if each patch does what the task asks.
- Stop and report if the scored runs pass 26 USD.

**What the result decides.** BENEFIT: law 1 stays for a measured reason. BINDS WITH NO MEASURED BENEFIT: it changes the route and nothing that costs; the operator decides. NO MEASURED EFFECT: the last measured hint for the law on 5.6 is gone, and the recommendation to the operator is to take its 153 bytes out again. Nothing is removed on this row alone.

**Prediction:** LAW BINDS WITH NO MEASURED BENEFIT (on t3 the bytes read were 33.4 and 33.1 kB). Confidence: low.

**Limits:** as A-77; the tasks are chosen where the law has room; e1 is the task that gave the idea, so its result is a replication and the other three are new.

**Result (2026-12-30, 72 scored runs, 0 not valid, 24.27 USD): NO MEASURED EFFECT.** 19 of 36 runs with the law call `symbols`, 18 of 36 without: +0.028, p = 1.00, 95% interval -0.083 to +0.167. The interval stays under the line of +0.20.

| Task | Runs that use `symbols`, law | no law | `share`, law | no law | kB read, law | no law |
|---|---|---|---|---|---|---|
| e1 first wait (t3 of A-77) | 9 of 9 | 7 of 9 | 0.198 | 0.157 | 34.3 | 31.7 |
| e2 try again on 429 | 1 of 9 | 3 of 9 | 0.028 | 0.072 | 21.7 | 22.1 |
| e6 refuse a blank text | 9 of 9 | 8 of 9 | 0.212 | 0.129 | 34.4 | 36.6 |
| e8 leave out blank chunks | 0 of 9 | 0 of 9 | 0.000 | 0.000 | 11.7 | 10.2 |
| all | 19 of 36 | 18 of 36 | 0.109 | 0.090 | 25.5 | 25.1 |

- The hint of A-77 did not come back at its size: on the same task the arm without the law went from 4 of 10 to 7 of 9 runs. Both samples together give 18 of 19 against 11 of 19 (Fisher p = 0.02), but this holds the sample that gave the idea, so it overstates. The three new tasks alone give -0.037 (-0.185 to +0.111).
- The room was in e2 and e8, and there the law did not help: 1 of 18 runs with it, 3 of 18 without. On e1 and e6 the pilot of two runs was a poor guide: 15 of 18 runs use `symbols` without the law.
- No verdict: `share` +0.020 (-0.008 to +0.048); on e6 alone +0.083 (+0.045 to +0.127, p = 0.001), one of 28 looks at single tasks, with no gain in bytes (-2.2 kB, p = 0.43) or cost; 11.5 and 11.5 calls, 0.336 and 0.338 USD a run, shell 4.0% and 0.7% of source-read calls (p = 0.37), one whole read in each arm.
- A text check finds the asked change in all 72 patches. Nothing was compiled.
- The prediction (LAW BINDS) failed.

**The primary measure was a poor one (operator, 2026-12-30: look at the losses, not at the total).** It counts a call of `symbols` as a success. The saved runs show that it is not one: 29 of the 30 body reads were `symbols(name="RemoteEmbedder")`, which gives the 17 lines of the struct (917 bytes) and no method. All 30 were followed by a range read of the same file. No run asked for `Type/method`. So `symbols` came on top of the range read and did not replace it, and the verdict above says only that the law does not change the number of such calls.

**Classes of loss (all 72 runs, `loss.py` and `classes.py`, no new run):**

| Class | Runs, law | no law | What it costs | Whose |
|---|---|---|---|---|
| A. A type body comes without its methods, and the answer does not say where they are | 14 of 36 | 15 of 36 | one call of 0.9 kB that does not help the edit | tool |
| B. `read_file` cuts a range at about 9 kB (75 reads); a second read gets the rest | 32 cut, 16 read again | 33 cut, 18 read again | 42 calls; only 7 model turns, because most run beside other work | tool |
| C. Source read outside the items that the patch changes | all | all | e1 17.4, e2 6.5, e6 15.8, e8 5.0 kB a run (18% to 37% of all tool output); an upper bound, since tests to copy from are in it | agent |
| D. Guide text added to answers | all | all | 2.4 to 5.9 kB a run (9% to 12%) | tool |
| E. An edit call that is not valid JSON | 1 | 1 | 4 calls, 4 turns | agent |
| F. `git diff` or `git status` after the edit | 20 | 17 | 1.2 to 5.3 kB a run; a check, not clearly a loss | agent |
| G. Search with no index, loading of tools | all | all | one turn a run | this setup, not the field |

- No class differs between the arms by more than 3 of 36 runs. Law 1 acts on none of them.
- A range read of a method is not a loss by itself. `embed` is 180 lines: `symbols(name="RemoteEmbedder/embed", include_body=true)` gives it whole in one call, and a range read gives the same bytes. The gain of the right route is the second call of class B.
- `symbols` often goes out beside the first `grep`, before the agent knows the file. The `grep` answer then gives line numbers, and a range read follows.
- The `symbol-navigation` guide, which names `Type/method`, reached 41 runs. One of them read a body with `symbols` after it.
- **The largest loss of the field is not in this instrument.** Shell reads are 92% of source reads on 5.6 in the field (correction in [[2026-12-15-a-68-remove-iron-law-1-from-the-served-slice-for-a-measured]]) and 1% to 4% here (5% in A-77). Neither this row nor A-77 can say what law 1 does to it.

**Recommendation to the operator (replaces the pre-registered one).** Do not decide on law 1 from this row. The rule text says "take the bytes out again" on NO MEASURED EFFECT, but the measure behind it did not count a loss. Law 1 stays. Next: (1) reproduce the shell loss in the instrument, else no prompt text can be tested against it; (2) make the answer for a type name the `impl` blocks and the `Type/method` call (class A), and measure whether agents then ask for the method.

**Limits:** 5.6 only, four tasks on one crate; a removal would reach every model. The classes were made after the runs, so they are for finding causes, not a test. `score_ab.py` also misses a real read after a here-string or an empty heredoc; no score here changes.

## Closed

The prediction failed: no measured effect of law 1 on edit tasks (18 and 19 of 36 runs). Law 1 stays; the losses are classified in the entry.
