---
kind: entry
status: held
title: 'A-77: does Iron Law 1 move Opus 5.6 from range reads to symbols? Real-MCP A/B with and without the law'
closed: 2026-12-30
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> held codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** Iron Law 1 in the served `server_instructions` (`1. NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies. Line-range read_file is right for imports/glue.`). Arm `law` serves it; arm `nolaw` does not. Both binaries are built from the tree of `e53c12599`; the only difference is the fragment `iron-law-full-read.md`.

**Why this row.** The 14-day field reading of A-68 says RESTORE, but it cannot name a cause, and it holds no 5.6 session that was served the law. On 2026-12-30 the operator decided to restore law 1 and to measure it. This row is the controlled part.

**Instrument (attached files):** `run_ab.py` starts `claude -p` on `claude-opus-5-6` with the real MCP server of the arm, on a copy of a six-file Rust crate (`crates/codescout-embed/src` of the same tree, renamed). Native read, search, edit and shell tools are disallowed; no settings, plugin, hook or `CLAUDE.md` is loaded. Both arms get `field_context.txt`: the auto-mode paragraph of Claude Code that recommends `cat`, `head` and `sed -n`, and the session-start rules of the companion plugin, which themselves say `symbols`. Each run has its own state folder, because `codescout start` replaces itself by the installed release when it finds the release marker. `score_ab.py` takes the routes of `scripts/probe_law1_field_use.py`, each call counted once, and refuses a run whose transcript does not show the served text of its arm.

**Tasks.** t1: explain when `RemoteEmbedder` tries again and gives up. t2: name the functions from a model name to the chunk size. t3: make the first wait configurable (an edit). t4: the t1 question on a branch in a linked worktree.

**Pilot (not scored, 14 runs, 3.9 USD, all read by hand).** Without the law `symbols` is about a quarter of the source reads on t1 to t3 and none on t4 (3 runs). The rest are `read_file` ranges of 100 to 300 lines. So the deficit in the form that the law teaches exists, and `symbols` has room to rise. The shell habit of the field (93% on 5.6) does not appear: 1 shell read in 9 runs without the law. This eval cannot test if the law lowers shell reads. The law arm was run once for each task, and once more after a change of the run environment, to check the treatment.

**Pre-registered rule (fixed before any scored run).** 4 tasks, 2 arms, 10 runs each: 80 runs, random order, field context. Measure: `share` of a run = `symbols` calls / all source-read calls. Effect: mean `share` with the law minus without it, averaged over the tasks. Test: permutation inside each task (20,000 draws).
- DEAD INSTRUMENT if more than 8 of the 80 runs are not valid.
- LAW BINDS iff the effect is +0.10 or more and p < 0.05.
- LAW HARMS iff the effect is -0.10 or less and p < 0.05.
- Otherwise NO MEASURED EFFECT. If also the 95% bootstrap interval stays under +0.10, an effect of 10 points is excluded in this setup.
- Reported with no verdict: runs that use `symbols`, whole reads, shell reads, bytes read, calls, cost.
- Stop and report if the scored runs pass 25 USD.

**What the result decides.** LAW BINDS: law 1 stays for a measured reason. NO MEASURED EFFECT: the restore stands on the operator's decision and the A-68 rule alone, and the operator gets the question whether 153 bytes with no measured effect should stay. Nothing is removed on this row alone.

**Prediction:** NO MEASURED EFFECT (A-71 found none on Sonnet; the session-start rules already say `symbols`). Confidence: medium.

**Limits:** short single-task sessions, one small crate, one model, no `CLAUDE.md`; the field sessions are long.

**Result (2026-12-30, 80 scored runs, 0 not valid, 20.52 USD): NO MEASURED EFFECT.** With the law the mean `share` is 0.214, without it 0.198: +0.016, p = 0.62, 95% interval -0.042 to +0.073. The interval stays under +0.10, so by the rule an effect of 10 points on the mean of the four tasks is excluded. No single task excludes it: t4 is 0.000 in both arms, as in the pilot, and pulls the mean and its interval toward 0. Without t4 the effect is +0.021 (-0.056 to +0.098); t3 alone is +0.088 (+0.010 to +0.157, p = 0.055).

| Task | `share`, law | `share`, no law | Runs that use `symbols`, law | no law |
|---|---|---|---|---|
| t1 explain | 0.317 | 0.317 | 9 of 10 | 9 of 10 |
| t2 trace | 0.367 | 0.392 | 9 of 10 | 10 of 10 |
| t3 edit | 0.173 | 0.085 | 9 of 10 | 4 of 10 |
| t4 worktree | 0.000 | 0.000 | 0 of 10 | 0 of 10 |
| all | 0.214 | 0.198 | 27 of 40 | 23 of 40 |

- No verdict, also no difference: shell 5.3% of source-read calls with the law and 5.5% without; whole reads 0 and 0; 22.9 and 23.2 kB read (size of the JSON results); 8.4 and 8.1 calls; 0.258 and 0.255 USD a run.
- With and without the law the route is the same: `grep`, on t1 and t2 one `symbols` overview, then `read_file` ranges (median 154 lines). A body is read by `symbols` in 11 of 40 runs with the law and in 6 of 40 without. The difference is t3 alone (`symbols` on `RemoteEmbedder` with its body: 9 against 4 runs, Fisher p = 0.057). This is one of several secondary looks: an idea to test on edit tasks, not a finding.
- The answers do not differ in the points checked by code: 10 of 10 t3 patches in each arm add a builder and keep 500 ms, and 10 of 10 t4 answers name the 250 ms of the branch.

**What this bounds.** Averaged over four short tasks, serving law 1 changes the route of Opus 5.6 by less than 10 points; the edit task leaves a change open. Both arms also got the same advice twice without the law: in the session-start rules, and in the navigation guide that the server adds to the first `symbols` answer. The eval does not test the shell habit of the field, which did not appear here, nor long sessions. The fixture had no semantic index, so all 60 `search_by_description` calls found nothing, in both arms.

**Corrections to the pre-registered text (left as committed):** the pilot cost 3.8 USD, not 3.9; of its five law-arm runs only the source reads were read before the scored runs, the other calls after them; the plugins that are built into Claude Code were loaded, the same in both arms, and no user plugin was.

**Question for the operator (open):** should 153 bytes with no measured effect stay in the served prompt? Until an answer, law 1 stays, by the decision in A-68.

## Closed

The prediction held: NO MEASURED EFFECT over 80 valid runs. The question about the 153 bytes is with the operator.
