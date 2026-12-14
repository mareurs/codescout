---
kind: entry
status: dropped
title: 'Setup A/B: results of the pool-v2 cs/full screen (2026-11-10/11)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/setup-ab-fresh-v2-cs-screen-results-20261111` on 2026-12-14.**

Registration dbab6178ff09 (cs:1, full:1, profile v2, 4 tasks x 2 models = 16 planned), run data `/home/marius/work/claude/setup-ab-data/fresh-screen-v2-cs/live-screen-cs`. Started 2026-11-10 21:03, the batch ended itself 2026-11-11 01:49:47 with `stop-27-b0399b57` (admission rule: a run starts only while spent <= cap - reserve - per-call = $15; spent $15.668 after 12 runs). Not run: the four cells of nushell-18863. A second registration for exactly those cells exists (not run, no GO.json): `live-screen-cs-rest`, registration b115e328..., pool file `multilang-pool-fresh-v2-cs-rest.json` (commits 26e508477, 9079cdbc3), driver job tmp `fresh_screen_v2_cs_rest.py`.

Results (recorded grade): 10 of 12 pass. rust-analyzer-22992 4/4 (sonnet cs $0.32, full $0.77; opus cs $1.50, full $1.89). nushell-19052: sonnet cs FAIL ($0.69), sonnet full pass ($1.00), opus cs pass ($2.51), opus full pass ($3.11). nushell-19283: sonnet cs pass ($0.47), sonnet full pass ($0.55), opus cs pass ($1.20), opus full recorded FAIL ($1.65). Integrity ok on all 12, 0 native calls. Cost is 2.2x-8.6x the bare arm on the same task and model (cs 2.2x-3.8x, full 2.7x-8.6x; bare means come from earlier screens, n=3 only for rust-analyzer-22992, n=1 elsewhere, so not a paired comparison; the estimate from the old study ratios 2.4x/3.3x was too low). Bare arm on the same tasks: 19052 and 19283 passed in all four runs.

The two failures, each read by an opus subagent and checked by me in the logs:
- 19283 opus full: grader artifact. The test `completions::wrapped_rest_completer_chains_to_command_wide_on_flag_tokens::case_1_answers` printed a table between its name and ` ... ok` (grade.log:3745..3751); the record's log_parser needs the status on the name's line, so it counts the test missing. Real outcome pass (the binary's summary line `308 passed; 0 failed` at grade.log:4250, found by another session). Already recorded in bug 0a2929ec2a4f688f (status mitigated; the production parser is unchanged). The stored row is not rewritten; report the recorded 10/12 next to the corrected 11/12.
- 19052 sonnet cs: genuine agent defect. Test case_15_handlers_of_a_called_command_run_before_the_callers (P2P, passes in gold.log) got `[def finally, caller finally, caught a, caller finally]`. The agent orders handlers by a stamp, but compile_try pushes the catch handler before the finally handler, so in a try with both the finally runs first and twice. Gold reorders the pushes; both bare runs differ from the cs patch. The agent never ran a try/catch/finally and looked at the order, and never saw case_15 (not in the base tree). Not a tool problem: no missing navigation call.

Tool use over the 12 runs (stream.dedup.jsonl): run_command 169, edit_file 105, grep 102, read_file 89, edit_code 43, symbols 28, workspace 10, references 1, call_graph 0, symbol_at 0, semantic_search 0, memory/onboarding/get_guide 0. So the LSP and semantic tools stay unused with profile v2 and onboarded images, as in the old study (see [[research/setup-ab-audit-cs-usage-20261109]]). Friction seen in the two readers' transcripts: edit_file refused on `fn`, IL3 pipe block, read_file range overlapping a symbol, unprefixed tool names `symbols`/`read_file` (No such tool), rustfmt/clippy absent and no network for rustup in the image; each cost 1-2 turns, none caused a failure.

Context: [[research/setup-ab-fresh-v2-cs-registration-20261110]] (registration, prescan, frozen-tree incident).

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
