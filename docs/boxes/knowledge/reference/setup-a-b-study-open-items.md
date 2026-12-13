---
kind: entry
status: in-force
title: 'Setup A/B study: Open items'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Operator: rotate both token files (`/home/marius/.config/s5/token`, `token-claude-stef`) and the other exposed credentials listed in memory `research/setup-ab-eval`.
- Deferred minors: see the archived ledger (progress.md).
- Disk: `sab-*` images of the six pool tasks (run + arm ~20–45 GB each) stay for possible re-runs; images of dropped tasks (polars, gitbutler, sdk) and the sab-test-export-* fixtures were removed; `sab-armpre-cs-p18` and Stage 3 images kept. btrfs + containerd: `df` lags image removal by up to hours.
- Decisions 2026-11-03 (operator delegated items 1, 2, 4; item 3, token rotation, left to the operator): (1) numTurns: run.py NOT edited (hashed in three registrations); corrections for the two rows live in `/home/marius/work/claude/setup-ab-data/live-screen/row-corrections.json` (not git); the fix landed 2026-11-09 in `6f769dc55`. (2) obscura-477: kept in the screen results but labelled underspecified; drop or relabel it in any future pool. (4) Cleanup: removed idle clean worktrees Codex 3940, 9369, b541 and /tmp/codescout-real-task-20261024; their branches survive (research/reliable-agent-evaluation-20261023, research/author-cargo-artifacts-20261031, research/checked-real-task-20261024) and the detached b541 commit is now branch `keep/codex-b541-detached-9249f773b`; their small `.superpowers/sdd` ledgers (26 files) are copied to `/home/marius/work/claude/archive-worktree-scratch-2026-11-03/`. Left alone: Codex 615e (live, dirty, 39 min old commit) and gate-pool mutation-slot-0/1 (dirty pool slots). Docker images and build cache left alone: free disk 202 GB (90% used), no pressure; rebuilding sab-* images costs hours.
- Next steps if the study continues: a comparison stage would need cs/full arms for live tasks, a Qdrant template per task and a fresh registration (the numTurns fix is already in `6f769dc55`); replace or relabel obscura-477.

**Part of:** [[setup-a-b-study-stage-4b-live-rust-bare-arm-screen-finished]]
