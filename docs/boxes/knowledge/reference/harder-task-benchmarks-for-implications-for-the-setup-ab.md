---
kind: entry
status: in-force
title: 'Harder-task benchmarks for: Implications for the setup-ab study (my reading, not measured)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- A single-fix issue benchmark saturates (our own screen: 5 of 6 tasks passed by both models; SWE-bench Pro V2 now 90-98 % at the top).
- Candidates where grep alone should struggle: refactor / multi-file rename and cross-file reference tasks (AgentConnect rename result), large repos, and localization-only scoring à la SWE-Explore (HitFile / line recall, which does not need a patch to pass).
- Rust: Multi-SWE-bench Rust (239 instances; ripgrep, tokio, clap, nushell, bat, fd are repos we already use in Stage 1-3 images) is the best-covered Rust set, but its rates were measured on 2025 models and the instances are public (it states no contamination handling). SWE-bench Pro and Loc-Bench have NO Rust; SWE-Explore has 31 Rust instances.
- Contamination options seen: date cutoff (Loc-Bench, post Oct 2024), copyleft + private held-out (SWE-bench Pro), none stated (Multi-SWE-bench, SWE-Explore). For a Rust pool, only a date cutoff on fresh issues is available to us.
- Still unverified: Loc-Bench-style localization scoring on Rust (nothing found); CodeRAG-Bench, RepoBench, CrossCodeEval, LongCodeArena, SWE-Lancer never retrieved; a controlled grep-vs-embedding study with n and models.

**Part of:** [[harder-task-benchmarks-for-code-intelligence-tool-evaluation]]
