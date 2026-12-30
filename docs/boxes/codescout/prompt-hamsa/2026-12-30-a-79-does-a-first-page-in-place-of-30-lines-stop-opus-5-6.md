---
kind: entry
status: unobserved
title: 'A-79: does a first page in place of 30 lines stop Opus 5.6 from reading source twice? run_command, old against page'
closed: 2026-12-30
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> unobserved codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** what `run_command` shows of a shell read of source that is over the inline limit. `old`: the first 20 and last 10 lines, at most 2,000 bytes. `page`: the first page up to the limit, `stdout_shown`, `stdout_total`, and the call for the rest. No served text differs: law 1 is in both arms.

**Why this row.** On Opus 5.6 in the field, 559 of 2,559 shell reads of source were cut, and after 270 of them (48%) the agent read the same lines again; after an uncut read it did so in 1.5% ([[quality/frictions/2026-12-30-run-command-cuts-a-sed-read-of-source-to-30-lines-and-the]]). A-77 and A-78 could not see this: their agents loaded `symbols`, `grep` and `read_file` through ToolSearch at the start, which 7 of 138 field agents do.

**Instrument (attached):** `run_ab.py` of A-78 with `--shell-start`: the prompt asks for `git log` and `git status` first, as most field sessions begin in the shell. `claude-opus-5-6`, real MCP server, native tools disallowed, the same field context in both arms. `reread.py` scores: a REPEAT is a read (`sed -n` range or `read_file` range) of which 60% or more of the lines were asked for by an earlier read of the same file in the run, with no edit of that file between them.

**Pilot** (without law 1, old behaviour, 12 runs, 5.54 USD): 17 shell reads, 10 cut, all 10 read again. With `--shell-start` alone, e1 had 2 cut reads in each run, as many as with all tools loaded at the start, for 70% of the cost; so the scored runs use it alone.

**Pre-registered rule (fixed before any scored run).** Tasks e1 and e6 (they read long ranges), 2 arms, 8 runs each: 32 runs, random order, cap 15 USD.
- DEAD INSTRUMENT if the `old` arm has fewer than 8 cut shell reads in its 16 runs, or more than 3 runs are not valid.
- Primary measure: REPEATS in a run, `page` minus `old`, mean over the two tasks; permutation inside each task (20,000 draws).
- PAGE HELPS iff the repeats fall by half or more and p < 0.05.
- PAGE COSTS, and the change does not ship as it is, iff the bytes of tool answers in a run rise by more than 10%, whatever the repeats do.
- Otherwise NO MEASURED EFFECT.
- Reported with no verdict: calls, model turns, cost, cut reads, uses of the named next call, and if each patch does what the task asks.

**Prediction:** PAGE HELPS, bytes within 5%. Confidence: medium; the pilot has only 10 cuts.

**Limits:** two tasks on one crate, short sessions, one model, tools loaded through ToolSearch (the field loads them at the start). In the field 35% of the cut reads had no second read: a page gives those up to 7 kB more, and these tasks may not show that cost.

**Result (2026-12-30, 32 scored runs, all valid, 12.06 USD): DEAD INSTRUMENT.** The `old` arm had 5 cut shell reads in 16 runs; the rule asks for 8. So this row gives no verdict on the change. The prediction (PAGE HELPS) is not tested.

| | old | page | page - old |
|---|---|---|---|
| repeats in a run | 1.62 | 1.38 | -0.25, p = 0.54 |
| bytes of tool answers in a run | 49,985 | 52,006 | +4.0%, p = 0.24 |
| shell reads in a run | 1.12 | 1.12 | 0 |
| shell reads that were cut (old) or paged (page), in all | 5 | 9 | |
| calls, model turns, USD in a run | 10.8, 5.4, 0.38 | 11.3, 5.4, 0.38 | |

- **Why it is dead.** The pilot had 2 cuts in 5 of its 6 runs of e1; here 5 of 8 `old` runs of e1 read by `read_file` and had none. The choice of shell or `read_file` in the first read moves the whole run, and two pilot runs did not show how much it moves.
- **The primary measure was also wrong for the page.** It counts a read as a repeat when its lines were ASKED for before. After a page, the read of the lines that did not fit is the normal next step, and it counts too.

**What the reads show, looked at after the runs (no verdict).** Each cut or paged shell read, with the pilot runs:
- old, cut: 15 of 15 were followed by a new request for the same lines (scored runs alone: 5 of 5).
- page: 5 of 9 were followed by one, and each of the 5 asked for lines that its page had not shown (one of them also for line 345, which another page had). On the scored runs alone the difference gives Fisher p = 0.22. With the pilot it gives 0.01, but that number is too good: the pilot had no law 1, and it counts the cuts of one run as independent.
- One of the 9 was not a read: a script that edits a file, then `sed` and a long `git diff`. The page showed 192 of 238 lines and the agent did not ask for the rest. The review of the code found the same fault, and the page now needs that every part of the command reads or searches.
- The -0.25 in repeats comes from e6 alone (1.50 to 1.00), which had 2 pages. e1 had 7 pages and has 1.75 in both arms. So the mean does not show an effect of the page.
- No agent used the named `read_file("@cmd_…")` call: they ran `sed` again on the file from about the right line.

**What decides now.** The change is a correct answer to the read that was asked for, it has tests, and no rise in bytes is shown here (+4.0%, p = 0.24). Its effect on agents is not proven. The proof is the field count of the friction, at no cost: "cut, then the same lines read again" was 270 of 559 on 5.6. Count it again 14 days after the release, by lines DELIVERED and not by lines asked.

## Closed

Dead instrument: 5 cut reads in the old arm, 8 needed. The prediction was not tested. The field count of the friction decides, 14 days after the release.
