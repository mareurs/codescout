---
kind: entry
status: in-force
title: Setup A/B eval (codescout vs bare vs full) — Stage 3 COMPLETE; Stage 4 control batch DONE (2026-11-01 02:30), decision pending
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/setup-ab-eval` on 2026-12-14.**

> Current location (2026-11-25). The experiment harness, registrations, plans and specifications live on the local Git branch `research/setup-ab-eval`, checked out at `/home/marius/.codex/worktrees/4b34/codescout`. Raw evidence remains under `/home/marius/work/claude/setup-ab-data/`. The notes below describe the historical study and its original paths.

Branch `research/setup-ab-eval-20261027` in worktree `/home/marius/work/claude/codescout/.worktrees/setup-ab-eval` (from `experiments`), HEAD d297762f7, clean. Merge into `experiments` is ON HOLD (operator chose "merge locally"; a peer session has `bug-triage-2026-10-27.md` staged in the shared index; branch holds a `tools/setup-ab-eval/vendor/` tree). Spec Stage 0-3: `docs/superpowers/specs/2026-10-27-codescout-setup-ab-design.md`; report `docs/research/2026-10-31-setup-ab-stage3.md`. Raw evidence (not in git; keep): `/home/marius/work/claude/setup-ab-data/` (study/, live/, sdd-ledger-2026-10-27.md, sdd-ledger-2026-10-31-live-tasks.md). Related memory: `research/setup-ab-eval-token-files`.

## Stage 3 result (96 scored runs, $69.03 of $200)
Every comparison reads "worse" under the registered rule, on cost only: cost ratio 2.1-5.9 vs bare (90% interval above floor F 1.2-1.3), pass counts equal or within 1 task (ceiling). Foreign and private strata agree. Codescout arms read 5-8x more input tokens, 3-4x more turns. On these 12 easy tasks the plain agent already passes, so codescout's extra work is pure cost; it does not show codescout lowers quality.

## Stage 4: harder tasks from SWE-bench-Live MultiLang Rust
Tooling (committed, reviewed, tests OK): `tools/setup-ab-eval/multilang_records.py`, `multilang_grade.py`, `multilang_control.py` (reset to base_commit, test patch, [gold patch], rebuild, tests; gold run twice; parser under `unshare -rn`; lock; resume; pulled-image marker; registry-size cap 12 GB compressed + free-space rule max(40, 5*size+10) GB). Spec/plan: `docs/superpowers/specs|plans/2026-10-31-setup-ab-live-tasks*`. Records: `setup-ab-data/live/multilang-rust.jsonl` (171, sha256 bf2dd825...); post-cutoff (created >= 2026-07-01) = 68.
Control batch (50 tasks: images <= 12 GB compressed, no package-manager step; excluded 18 = 6 pm-network + 12 images 20-33 GB): 50 verdicts, 0 SKIPPED, 0 spend. Result: 10 ok, 39 REJECT, 1 ERROR (lean-ctx-969, gold patch does not apply). Reject reasons: expected tests fail at gold 35 (offline crate downloads, environment-broken tests), target test passes at base 12, flaky between two gold runs 8. Evidence: `setup-ab-data/live/controls-batch/<id>/control.json` (+ base.log, gold.log); id list `controls-batch-ids-50.json`; follow-up `stage4-followup.json`.
10 strict-ok tasks: rust-analyzer-22855/-22789/-22804/-22849/-22827, bindgen-3391/-3390, polars-28484, gitbutler-14920, rust-sdk-1021. Only 4 pass the hardness filter (>=2 files or >=40 added lines, <=600): rust-analyzer-22789, polars-28484, gitbutler-14920, rust-sdk-1021; the other 6 are 1-file, 1-14 line fixes (not hard).
Relaxed-gate analysis (done AFTER seeing controls; disclose if used): 11 more tasks pass if P2P tests that fail at both base and gold are dropped from the expected set; ALL 11 are obscura (same 71 environment-broken P2P tests in every obscura image); 5 of them pass the hardness filter (412, 477, 414, 447, 390) -> 9 hard tasks total, 5 from one repo.
Options not yet taken: 12 large-image tasks (20-33 GB compressed, need ~200 GB free, ~340 GB download, expect 2-3 ok); 3 package-manager hard tasks (need network, conflicts with offline grader); 3 June-2026 candidates <= 12 GB unchecked; 74 pre-cutoff Live tasks pass hardness (memorisation risk). Yield of the gate ~20% strict, ~8% usable-and-hard: reaching 12 hard tasks from Live Rust alone needs ~150 controlled tasks.
Stage 4b (NOT built): agent image + prompt + leak scan + runner/grader integration for Live tasks, fresh registration, bare-arm screen (needs the operator's spending go), then a fresh registered comparison on tasks where bare fails 30-70%.

## Operator to-do
Rotate both exposed tokens (`~/.config/s5/token`, `token-claude-stef`) and the old credentials in `~/.claude/settings.json` permissions.allow and old plugin caches. VPN may be reconnected now (no batch running).

## Known limitations of Stage 3 (disclose)
Frozen binary post-dates private fixes; private fixes post-date the model cutoff while 6 public tasks pre-date it; 5 private tasks replaced; two accounts; Skill/Task added to full arm and full has no Bash/Edit/Write; `compiled all targets` undercounts cs/full; frozen CLI 2.1.309; `--verbose` may inflate cost; default effort `medium`; reranker had no listener.
