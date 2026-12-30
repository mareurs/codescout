---
kind: entry
status: open
title: 'A-77: does Iron Law 1 move Opus 5.6 from range reads to symbols? Real-MCP A/B with and without the law'
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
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
