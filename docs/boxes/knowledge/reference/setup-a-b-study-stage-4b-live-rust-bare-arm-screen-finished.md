---
kind: entry
status: in-force
title: 'Setup A/B study — Stage 4b: Live Rust bare-arm screen (finished 2026-11-02)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/setup-ab-eval-live-screen` on 2026-12-14.**

> Current location (2026-11-25). The experiment harness, registrations, plans and specifications live on the local Git branch `research/setup-ab-eval`, checked out at `/home/marius/.codex/worktrees/4b34/codescout`. Raw evidence remains under `/home/marius/work/claude/setup-ab-data/`. The notes below describe the historical study and its original paths.

Branch `research/setup-ab-eval-20261027` was MERGED into `experiments` (merge commit be464f836, pushed to origin/experiments by the operator on 2026-11-02); the branch and its worktree `.worktrees/setup-ab-eval` were removed on 2026-11-02. The tools now live at `tools/setup-ab-eval/` in the main checkout: run `freeze_screen.py check` and any restart from there (screen-registration.json is tracked there; its command line in GO.template.json still names the old worktree path, so substitute the main-checkout path). Range e30119f88..4cabbac8a; registration commit 4cabbac8a. Evidence: `/home/marius/work/claude/setup-ab-data/live-screen/` (rows.jsonl, batch.jsonl, runs/, GO.json, screen-plan.json), builds under `.../live-tasks/<id>/`, SDD ledger + reports archived at `.../sdd-ledger-2026-11-01-live-screen/`. Spec + amendments: `docs/superpowers/specs/2026-11-01-setup-ab-live-screen-design.md` (read the pool v2/v3/v4 amendments and the operator runbook first).

## Parts

- [[setup-a-b-study-what-ran]] Setup A/B study: What ran
- [[setup-a-b-study-results-calibration-pass-counts-per-2-reps]] Setup A/B study: Results (calibration; pass counts per 2 reps)
- [[setup-a-b-study-obscura-477-and-the-numturns-anomaly]] Setup A/B study: obscura-477 and the numTurns anomaly (investigated 2026-11-03, read-only, no spend)
- [[setup-a-b-study-methodology-facts-to-disclose-in-any-write]] Setup A/B study: Methodology facts to disclose in any write-up
- [[setup-a-b-study-open-items]] Setup A/B study: Open items
