---
kind: entry
status: promoted
title: 'Validation backlog: Stage 4b hard-task eval, non-codescout box + S2 gate, and cross-harness smoke'
closed: 2026-12-08
created: 2026-12-04
entry_kind: residual
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Four external validation steps remain before locking the full v2 scope:
1. **Stage 4b A/B eval (existential gate):** Compare `bare` vs `codescout --profile code-intel` (5–6 compound tools, <8 KB schema, zero hard-deny hooks, zero policeman guards) on 10–12 hard multi-file tasks (`30–70%` bare failure rate). Kill/pivot if cost >1.3x bare without >= +10% pass rate.
2. **External `box` + S2 gate:** Run `box` on a non-`codescout` repository for 20+ sessions (filtering out automated hook/builder traffic) and evaluate the S2 gate (`laws` delivery at edit: >=50% coverage at <=2 KB/session).
3. **Cross-harness smoke:** Run 5 identical multi-file tasks across Claude Code (`ToolSearch`), Antigravity CLI (`call_mcp_tool` lazy MCP), and Codex without `PreToolUse` hard-denies to measure spontaneous adoption and error rate.
4. **Dec 11–12 runtime evals:** Close the scheduled `IL-1`, `IL-2`, and worktree-guard post-relaxation measurements in `runtime/runtime`.

**Why it matters later:** `usage.db` (`284,765` rows) covers only `codescout` itself, and Stage 3 (`setup-ab-eval.md`) only measured easy ceiling tasks (`2.1x–5.9x` cost). These four gates close the remaining blind spots.

**Status 2026-12-07 (review):** Gate 1: the Harbor kit runs both arms, and the bare screen found 10 tasks in the 30-70% band (5 Python, 5 Rust; [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]]). A paired run of both arms on the 10 band tasks at k=10 (jobs `pair-bare-1`, `pair-ci-1`, 100 trials per arm, 3 concurrent per arm, bundle `1b134bc2c`) started about 10:25 UTC on 2026-12-07 from another session; results go to the harnesses box. Gates 2 and 3: not started. Gate 4: scheduled for 2026-12-11 and 2026-12-12.

**Two problems found before the code-intel run:**
- **The eval measures adoption before value.** In the smoke, the code-intel agent had the 7 tools and the server instructions in context and made 0 codescout calls (8 and 13 Bash calls); the 2026-11 Setup A/B cs screen made 1 `references` call in 12 runs. An arm that calls no codescout tool is the bare arm plus 12,219 bytes of tool definitions, so the kill rule would end code-intel for the agent not choosing the tools, not for the tools not helping. The operator must state the question first: (a) does a default agent gain from the tools, adoption included, or (b) do the tools help when the agent uses them. Update 11:20 UTC: the smoke was one task. In the first 10 finished `pair-ci-1` trials (`summarize.py`), 7 made codescout calls (1 to 8 each; mostly `read_file`, `symbols`, `references`, `search_by_description`), and 3 made none (agno-8148, as in the smoke; nesquena-3069; oxc-22623). So adoption is partial, not zero, and the paired run measures it per trial; no separate pilot is needed.
- **The pass-rate half of the kill rule cannot be tested at 10 tasks x k=3.** An approximate two-proportion count (p about 0.5, alpha 0.05, power 0.8): 30 trials per arm detect a difference of about 35 points; +10 points needs about 380 trials per arm (about $70 per arm at $0.181 per trial; the limits are wall time and host load). The cost half can be tested: with the measured SD of $0.066 per trial, a 1.3x cost (+$0.054) needs about 24 trials per arm by 16 sd^2 / gap^2. The paired run has 100 trials per arm, which detects a pass-rate difference of about 20 points by the same count (pairing by task can lower that; not computed) ([[2026-12-05-run-to-run-variance-a-harness-comparison-needs-about-39-to]]).

**Gate 2, first read 2026-12-07 18:45 UTC (report-poc; rule fixed before the read in [[2026-12-07-gate-2-on-report-poc-the-rule-is-fixed-before-its-data-is-read]]):** no verdict yet.
- G2-S2: window 2026-12-02 07:44 to 2026-12-07 18:45, 5.5 days, under 7, so no ruling. (a) 4 of 4 combinations delivered before the edit, under the 20 that a ruling on (a) needs. (b) average 236 B per pair over 125 pairs, within 2 KB (p99 2990 B, max 3697 B). (c) reach 32 of 125 pairs (25.6%). (d) use 2 of 32 pairs (6.2%), a floor. First run needed a script fix (`a1cbefaa7`): the binary check ran git in report-poc and left out all 119 delivery rows.
- G2-use: 11 distinct Claude Code session ids author a `log:` line in the window; 16 since the boxes began. The rule needs 20. Of 487 `log:` lines, 6 carry no session id (`created codex`) and are not counted.
- Next read: at or after 2026-12-09 08:00 UTC, when the window reaches 7 days. The same two commands; the rule does not change.

**Gate 2, descriptive read 2026-12-08 20:34 UTC (operator asked for it early; no ruling, window 6.5 days):** G2-S2 (a) 8 of 10 combinations delivered before the edit (80.0%), under the 20 that a ruling on (a) needs; (b) 171 B average per pair over 301 pairs (p99 1666 B, max 3697 B); (c) reach 67 of 301 pairs (22.3%); (d) use 2 of 67 (3.0%), a floor. G2-use: 13 distinct session ids author a `log:` line dated 2026-12-02 or later (18 since the boxes began); the rule needs 20. The date filter is by day, so it also counts lines of 2026-12-02 before 07:44.

**Gate 1 result 2026-12-07 (run owner `kat:e3a26c2d`; record in harnesses, `f15fcbc4b`):** 300 trials, 0 `EXC`. By the plan of [[2026-12-07-stage-4b-paired-run-the-verdict-reads-cost-first-by-task]]: code-intel against bare costs ×1.37 [1.23, 1.53], pass −0.05 [−0.16, +0.06], so **inconclusive** (the cost interval is not wholly above 1.3 and does not hold 1.0). Full against bare costs ×1.75 [1.45, 2.20], pass +0.00 [−0.13, +0.15], so **kill**. Re-run here: `analyze_pair.py` on the attached `pair-all.jsonl` prints the same intervals and verdicts. Adoption: 64 of 100 code-intel trials chose a codescout call (2.6 per trial); full's 100 of 100 is forced by the mod's redirects and is not comparable. The next step that the plan requires for an inconclusive result: a second set of band tasks, which needs a new bare screen (81 of 111 tasks unscreened, every TypeScript, Java and Go task among them). The record's arm times were first written in Harbor's local stamps (UTC+2) and are corrected to UTC in `dc7e8c595`: bare 10:27–17:09, code-intel 10:27–18:35, full 12:03–19:23.

**Gate 1 next step, 2026-12-08:** the second band set is decided and fixed before any trial in [[2026-12-08-stage-4b-second-band-set-15-unscreened-python-and-rust-tasks]] (`cdedc7a0e`, run owner `kat:e3a26c2d`, approved by their user). The bare screen `screen2-bare-1` (k=3) started about 07:15 UTC; the band tasks get indexes and the three arms after it. The pooled interval of both sets decides code-intel. Caveat from that entry (corrected in `dc06d6121`): all 15 tasks share a repository with an already screened task, so the replication is less independent than a fresh set. Nothing to do here until the screen ends.

**Gate 1 deferred, 2026-12-08 (operator ruling):** the screen found 4 band tasks, and the arms on them are not run. Gate 1 waits for two things: code-intel stable after the deep-optimization phase, and a task set with more complex tasks, where codescout could benefit; the present set does not measure them. The verdicts of the first set stay in force meanwhile: code-intel inconclusive, `full` kill. Ruling and simulation: [[2026-12-08-stage-4b-second-band-set-15-unscreened-python-and-rust-tasks]].

## Closed

**Promoted to:** [[2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]]
