---
kind: entry
status: done
title: 'e7b-2: deferred minors and eight live ledgers that the params refusal now blocks'
closed: 2026-11-27
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
status_since: 2026-11-27
---

**What:** E7b-2 is on `experiments` (`15d96fff3`). The whole-branch review deferred these minors, and one fact needs a decision.

**The live params ledgers moved (E7b-3, 2026-11-26).** claim-decay, system-retrospective-improvements, tool-usage-patterns, review-catches, provenance-subsystem and open-issue-work-queue are boxes (plan `docs/superpowers/plans/2026-11-26-artifact-identity-plan-e7b3-params-ledgers-into-boxes.md`); codex-pilot-checks-2026-10-13 is archived; the research index is retired. What E7b-3 left is the entry `e7b-3: what the params-ledger moves left`.

**Deferred minors (Task 3):** M-4 two refusal texts for `params_path` in `create` (`create.rs:412`); M-6 one test case dropped, not converted; N-3 catalog and sidecar disagree on `entry_collection`, no test; N-4 `update_entry` refusal names the hex id on the direct path and the typed key through the adapter; nit at `artifact.rs:1551` (the comment says `update_entry` takes no labelled key, but `id` is labelled); the refusal says "<doc> keeps its entries in augmentation params" even for a new document.
**Deferred minors (Task 4):** `_abs_path` and the identical `BodyWrite`/`FrontmatterWrite` variants of `Access` (collapse to read/write, drop `abs_path`, fix call-site comments in one commit; the plan fixed the 4-argument signature); `edit_file/mod.rs:886-889` BodyWrite rationale.
**M-7 text left:** `artifact-cutover.md` (5 hits), `cross-machine-catalog-resume.md:307,316`, `guide_index.rs:817` (fixture), `shape_census.txt:35`, `entry-citations.md:12`, `librarian.md:73`, `prompts/mod.rs:3045`.

**Worth keeping:** E7c owns the `Access` collapse (it removes the old write arms too). The ledger of every ruling: `.superpowers/sdd/2026-11-25-artifact-identity-plan-e7b2-params-leave-the-store/progress.md` in `.worktrees/e7b2-params-refusal-20261125`.

## Now

Plan E7c-1 (branch `feat/e7b2-params-refusal-20261125`, 2026-11-26) closed these:
- Task 3, M-4: `doc(create)` refuses `augment.params_path` with the same text as `params` and `entry_collection` (`params_write_refusal`, `create.rs`); the second text and its F4 comment are gone, and the test `create_augment_refuses_params_path_with_the_params_refusal` pins the one text.
- Task 4: `Access` is `Read` or `Write`, the unread `abs_path` argument of `guard_not_librarian_managed` is dropped with every call site, and the `BodyWrite` rationale in `edit_file/mod.rs` is gone with the variant.
- The old arm of `update_entry` and of the other params writers is removed with the writers' old arms; `params_refusal.rs` names no arm.

Left (not re-checked by E7c-1): Task 3 M-6 (a test case dropped, not converted), N-3 (catalog and sidecar disagree on `entry_collection`, no test), N-4 (the `update_entry` refusal names the hex id on the direct path and the typed key through the adapter), the `artifact.rs` comment about `update_entry` and labelled keys, the "keeps its entries in augmentation params" wording for a new document, and the M-7 text hits (`artifact-cutover.md`, `cross-machine-catalog-resume.md:307,316`, `guide_index.rs:817`, `shape_census.txt:35`, `entry-citations.md:12`, `librarian.md:73`, `prompts/mod.rs:3045`).

## Closed

Verified at the bytes: M-6 (the test file went with the namer in 6062f166b), N-4 (fixed in 85e8650a1) and the augmentation-params wording (85e8650a1) no longer held. N-3 is pinned in bfe967be1. The M-7 text hits and the artifact.rs comment are fixed in d86309ade. Stays: guide_index.rs:817 (a parser fixture) and shape_census.txt:35 (raw usage data). entry-citations.md:12 and librarian.md:73 already stated the refusal.
