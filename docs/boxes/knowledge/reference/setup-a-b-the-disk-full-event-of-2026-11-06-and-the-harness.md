---
kind: entry
status: in-force
title: 'Setup A/B: the disk-full event of 2026-11-06 and the harness-validity rules it adds'
created: 2026-12-29
entry_kind: reference
log:
- '2026-12-29 in-force created codescout:11524cc6-514a-433f-9da3-1e332885a596'
revisit_by: 2027-03-29
status_since: 2026-12-29
---

**Moved from the topic `research/setup-ab-enospc-20261106` on 2026-12-29.** The topic was never committed on a branch. The text is as it was written then; later facts are in the related entries.


## What happened (verified)
- Host /home ran out of space for ~1 minute (kernel journal: systemd-coredump could not store rust-lld cores; crashpad write errors in desktop apps). Docker daemon stayed up. Free space before/after: ~63 GB / 71-78 GB.
- Hit exactly one of my results: nushell-19054's gold-state test run died linking (`collect2: ld terminated with signal 7 [Bus error]`, evidence/nushell__nushell-19054/run-20261106T071622559734Z/gold.log). The strict gate then saw no F2P and no P2P (reasons 'no fail-to-pass test', 'p2p_empty') and wrote gate-failed.json: a POISONED marker. Cleared on purpose (renamed gate-failed.cleared-infra-enospc.json, note infra-retry-2026-11-06.txt, image sab-fresh-nushell__nushell-19054:b2 removed) so the task is rebuilt. The anti-retry rule is for outcomes, not for infrastructure faults shown in the log.
- Integrity: 331 JSON/JSONL files of mine parse (records.jsonl 9 lines, spec-verdicts 9 entries); the batch-1 screen (finished 2026-11-05 21:10) predates the event.
- Likely cause of pressure: concurrent nushell grade containers (each writes ~29 GB into its layer while cargo test links) from another session's arms plus my builds.

## Rules going forward
1. A gate result is only a result if its logs show no infrastructure fault: grep gold/base logs for "Bus error", "No space left", "linking with", "signal 7", "Killed" before accepting a gate-failed marker; if found, clear the marker with a written reason and rerun.
2. Check free space before each stage of a queue (>= 45 GB before a nushell build or grade) and do not run two heavy docker stages at once.
3. Every screen gets the standing audit before any pass/fail is interpreted: recorded == recomputed-from-grade.log (strict parser), tolerant parser comparison, declared-vs-parsed test counts, one result record per stream, OOM/cap/integrity flags (script: audit_rows.py in the job tmp, results in live-screen/audit-rows.json), then a gold-patch replay x2 and an empty-patch replay through the real grader (run.load_task_from_bundle(id).grader(gdir)(patch, name)) per task; a task enters a pool only if gold passes twice.
4. Builder improvement to schedule (SDD): classify ENOSPC / Bus error / OOM signatures in gate logs as an infrastructure error (control error), never as gate-failed.

## Relations

**Relates to:** [[setup-a-b-fresh-tasks-batch-2-2026-11-06-why-candidates-were]]
