---
kind: entry
status: open
title: 'A-78: does Iron Law 1 make Opus 5.6 read by symbols on edit tasks? The A-77 instrument on four edits with room'
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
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
