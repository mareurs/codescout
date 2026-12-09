---
kind: entry
status: recorded
title: 'T-16: Reporting a three-command local subset as "the gate"'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-16
**Tool:** run_command
**Verdict:** debatable
**Session:** 2026-08-06
**Summary:** Ran cargo fmt --check, cargo clippy --all-targets -- -D warnings and cargo test, found them green, and proceeded through merge preparation treating the branch as gate-clean. The calls are defensible (--all-targets is a superset of CI's clippy); the defect is the *inference* — three commands on one host OS with default features reported as the merge gate. The real gate in .github/workflows/ci.yml is a 3x3 matrix (ubuntu/macos/windows x default/local-embed/no-features) plus Format, Clippy, Tool Docs Sync, MSRV, windows-gnu and Audit Doc Refs, so the three local commands cover one of nine test cells. Proof standard met: running the two non-default configs locally surfaced five genuine failures the default build cannot see (two compile-time in tests/link_scan.rs and src/server.rs's make_server using librarian symbols with no #[cfg]; three behaviour-time in server::tests asserting the artifact tool is registered), and gh run list --branch experiments then showed failure on every run back to 2026-07-13.
**Prompt gap:** CLAUDE.md's 'run cargo fmt, cargo clippy -- -D warnings, cargo test before completing any task' is per-task hygiene that reads as a complete gate, and docs/RELEASE.md's ship sequence reinforced it with no mention of feature configs or of consulting CI at all. Partially closed: docs/RELEASE.md now carries a Large-Cohort Promotion section listing all five steps with the ancestry check first. Residual is a single local alias that runs all five — ROADMAP standing backlog; narrative in F-3.

### T-16 — Reporting a three-command local subset as "the gate"

**Tool:** `run_command` · **Verdict:** debatable · **Observed:** 2026-08-06.

Ran `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, found
them green, and proceeded through merge preparation treating the branch as gate-clean.

The **calls** are defensible — `--all-targets` is a superset of CI's `cargo clippy`, so that
part was stricter, not looser. The defect is the **inference**: three commands on one host
OS with default features were reported as the merge gate.

**What the real gate is.** `.github/workflows/ci.yml` runs a 3x3 matrix
(ubuntu/macos/windows × default/local-embed/no-features) plus `Format`, `Clippy`,
`Tool Docs Sync`, `MSRV`, `windows-gnu` and `Audit Doc Refs`. The three local commands cover
**one of nine** test cells.

**Proof standard met — the alternative was run.** Executing the two non-default configs
locally surfaced five genuine failures the default build cannot see: two compile-time
(`tests/link_scan.rs` and `src/server.rs`'s `make_server` using `librarian` symbols with no
`#[cfg]`) and three behaviour-time (`server::tests` asserting the `artifact` tool is
registered). Feature-gate rot is invisible to a default-features build **by construction**.
`gh run list --branch experiments` then showed failure on every run back to 2026-07-13.

**Prompt gap.** CLAUDE.md's *"Run `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`
before completing any task"* is per-task hygiene that reads as a complete gate, and
`docs/RELEASE.md`'s ship sequence reinforced it (*"tests passing, clippy clean"*) with no
mention of feature configs or of consulting CI at all. Partially closed: `docs/RELEASE.md`
now carries a *Large-Cohort Promotion* section listing all five steps with the ancestry
check first. Residual is a single local alias that runs all five — ROADMAP standing backlog;
narrative in F-3.

**Valid:** dated 2026-08-06
