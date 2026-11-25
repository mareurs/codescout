---
kind: entry
status: open
title: 'e7b-2: deferred minors and eight live ledgers that the params refusal now blocks'
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**What:** E7b-2 is on `experiments` (`15d96fff3`). The whole-branch review deferred these minors, and one fact needs a decision.

**Eight live ledgers are refused.** Their sidecar prompts and bodies still tell a session to run `append_entry` or `update_entry`: review-catches (RC), provenance-subsystem (PV), tool-usage-patterns (T), claim-decay (DC), open-issue-work-queue, system-retrospective-improvements, codex-pilot-checks-2026-10-13 (12 entries), and legibility-backlog (dormant: its writer is refused). `docs/research/README.md` holds 15 more params entries. `reconnaissance-patterns` (R-N) is a prose ledger, not one of them. No box exists for T, PV, RC, DC. They need `migrating-trackers` before a release. The E7b measure counted only windows and hamsa.

**Deferred minors (Task 3):** M-4 two refusal texts for `params_path` in `create` (`create.rs:412`); M-6 one test case dropped, not converted; N-3 catalog and sidecar disagree on `entry_collection`, no test; N-4 `update_entry` refusal names the hex id on the direct path and the typed key through the adapter; nit at `artifact.rs:1551` (the comment says `update_entry` takes no labelled key, but `id` is labelled); the refusal says "<doc> keeps its entries in augmentation params" even for a new document.
**Deferred minors (Task 4):** `_abs_path` and the identical `BodyWrite`/`FrontmatterWrite` variants of `Access` (collapse to read/write, drop `abs_path`, fix call-site comments in one commit; the plan fixed the 4-argument signature); `edit_file/mod.rs:886-889` BodyWrite rationale.
**M-7 text left:** `artifact-cutover.md` (5 hits), `cross-machine-catalog-resume.md:307,316`, `guide_index.rs:817` (fixture), `shape_census.txt:35`, `entry-citations.md:12`, `librarian.md:73`, `prompts/mod.rs:3045`.

**Worth keeping:** E7c owns the `Access` collapse (it removes the old write arms too). The ledger of every ruling: `.superpowers/sdd/2026-11-25-artifact-identity-plan-e7b2-params-leave-the-store/progress.md` in `.worktrees/e7b2-params-refusal-20261125`.
