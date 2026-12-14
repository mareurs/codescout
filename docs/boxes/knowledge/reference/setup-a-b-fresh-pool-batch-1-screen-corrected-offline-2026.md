---
kind: entry
status: dropped
title: 'Setup A/B fresh pool: batch-1 screen corrected offline (2026-11-07)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/setup-ab-fresh-corrections-batch1-20261107` on 2026-12-14.**

Script: job tmp corrections_batch1.py (not git). Output: setup-ab-data/fresh-screen/live-screen/corrections-batch1.json. rows.jsonl is NOT edited. It re-grades the 14 saved grade.log files with the grader's own expected_sets and grade.verdict.

Recorded 9/14 pass. Tolerant parser (template 3) for nushell: 12/14. Tolerant parser and P2P hazard tests removed: 13/14.
- nushell-19172 opus and nushell-19283 sonnet: parser artifacts (now pass).
- nushell-18863 both models: fail only because of two P2P hazard tests (`last_result::mixed_str_length_result_does_replace_last`, `commands::table::collapse_expand::table_expand_top_level_error_list_still_throws`); with them removed both pass.
- Only RA-22992 Sonnet still fails (a real F2P failure, `regression_22820`).
- 18976, 23115, 23586: pass for both models in every variant.

Meaning: the fresh pool is saturated for bare sonnet-5-5 and opus-5-5 at medium effort. Only RA-22992 discriminates (Sonnet fails, Opus passes). A v2 screen on the same tasks adds a second rep, not new difficulty. The lever is harder tasks (larger multi-file PRs, other languages, lower effort), not more of the same.

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
