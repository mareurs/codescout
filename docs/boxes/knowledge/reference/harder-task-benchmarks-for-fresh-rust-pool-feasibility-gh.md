---
kind: entry
status: dropped
title: 'Harder-task benchmarks for: Fresh Rust pool feasibility (gh count, 2026-11-04, read-only, no spend)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Script (not in git): job tmp `pool_count.py`; output `/home/marius/work/claude/setup-ab-data/pool-feasibility-2026-11-04/candidates.json`. Method: GraphQL search per repo for PRs merged on or after 2026-07-01 with a linked closing issue (`linked:issue`, re-checked from `closingIssuesReferences`); 32 Rust-heavy repos; a PR is a candidate if it touches >= 2 non-test .rs files and >= 1 test path (tests/, *_test.rs, testdata, fixtures, snapshots). Note `GITHUB_TOKEN` in this shell is invalid (HTTP 401): run `env -u GITHUB_TOKEN gh ...` to use the stored login. 2026-07-01 is MY knowledge cutoff (June 2026); the cutoffs of sonnet-5-5 and opus-5-5 are not verified.
- Totals: 3,037 merged PRs with linked issues; 2,720 fetched (ruff 436, uutils 456 and oxc 325 were capped at 300 each, so undercounted). 711 candidates with >= 2 Rust source files + test; 482 with >= 3; 320 with >= 3 AND an issue created after the cutoff; 187 with >= 5 Rust source files AND issue after the cutoff.
- Where they are (>= 3 files + test + issue after cutoff / >= 5 files): biome 54/36, oxc 52/26, rolldown 29/17, nushell 34/25, swc 27/10, ruff 20/17, obscura 20/13, uv 16/9, uutils 16/4, zellij 14/7, rust-analyzer 12/8, rust-clippy 5/1, tokio 4/2, cargo 3/3, bat 3/1. ripgrep, clap, bytes, tracing, serde, helix, alacritty, zoxide, wezterm have 0 (too few PRs).
- NOT established: these are PR-level candidates only. Each still needs a test that fails before the fix and passes after (F2P), a buildable pre-fix commit, an issue that actually specifies the tested behaviour (obscura-477 failed this), and manual or scripted checks that a "test path" is a real test (biome, oxc, swc, rolldown tests are mostly snapshot fixtures, and ruff and uv mix Python). Expect a large drop from 320.

**Part of:** [[harder-task-benchmarks-for-code-intelligence-tool-evaluation]]

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
