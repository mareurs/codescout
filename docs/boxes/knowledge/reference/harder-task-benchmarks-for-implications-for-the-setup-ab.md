---
kind: entry
status: dropped
title: 'Harder-task benchmarks for: Implications for the setup-ab study (my reading, not measured)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- A single-fix issue benchmark saturates (our own screen: 5 of 6 tasks passed by both models; SWE-bench Pro V2 now 90-98 % at the top).
- Candidates where grep alone should struggle: refactor / multi-file rename and cross-file reference tasks (AgentConnect rename result), large repos, and localization-only scoring à la SWE-Explore (HitFile / line recall, which does not need a patch to pass).
- Rust: Multi-SWE-bench Rust (239 instances; ripgrep, tokio, clap, nushell, bat, fd are repos we already use in Stage 1-3 images) is the best-covered Rust set, but its rates were measured on 2025 models and the instances are public (it states no contamination handling). SWE-bench Pro and Loc-Bench have NO Rust; SWE-Explore has 31 Rust instances.
- Contamination options seen: date cutoff (Loc-Bench, post Oct 2024), copyleft + private held-out (SWE-bench Pro), none stated (Multi-SWE-bench, SWE-Explore). For a Rust pool, only a date cutoff on fresh issues is available to us.
- Still unverified: Loc-Bench-style localization scoring on Rust (nothing found); CodeRAG-Bench, RepoBench, CrossCodeEval, LongCodeArena, SWE-Lancer never retrieved; a controlled grep-vs-embedding study with n and models.

**Part of:** [[harder-task-benchmarks-for-code-intelligence-tool-evaluation]]

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
