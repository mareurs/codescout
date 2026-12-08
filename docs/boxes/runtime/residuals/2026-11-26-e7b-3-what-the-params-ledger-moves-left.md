---
kind: entry
status: open
title: 'e7b-3: what the params-ledger moves left'
created: 2026-11-26
entry_kind: residual
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**What:** E7b-3 moved six params ledgers into boxes (`claim-decay`, `system-retrospective-improvements`, `tool-usage-patterns`, `review-catches`, `provenance-subsystem`, `open-issue-work-queue`: 270 entries, each verified 1:1 by `docs/research/data/2026-11-26-e7b3-ledger-to-box.py verify`), archived `codex-pilot-checks-2026-10-13`, and retired the research index. This is what remains.

**Archived ledgers whose sidecar still tells a session to run `append_entry` with `entry_collection` (refused since E7b-2):** `fable-tuning-findings`, `fable-tuning-tasks`, `structural-debt-refactor`, `tracker-management-redesign` (and `test-escape-hardening`, `iron-law-gate-firing-audit`, which declare an `entry_collection` without an instruction). Their documents are under `docs/trackers/archive/`, so nobody writes them. Remove the six sidecars with the E8 migration, or earlier if a session reads one.

**Five `Bug:` lines hold a fenced dead id.** [[2026-11-26-bl-16-worktree-activation-diverges-memory-set-and-sub:BL-16]], [[2026-11-26-bl-38-the-librarian-guard-is-blind-to-any-artifact-whose:BL-38]], [[2026-11-26-bl-65-the-cli-s-doctor-exposes-no-fix-so-all-six-repairs-are:BL-65]], [[2026-11-26-bl-75-terminal-status-with-caveat-is-77-of-the-doctor-report:BL-75]] and [[2026-11-26-bl-77-body-snapshot-row-indices-cannot-tell-which-table-a:BL-77]] of the box `open-issue-work-queue` cite bug ids whose files moved or were archived. The script fenced them to keep the record verbatim (the `dead` map in the script). REPAIRED 2026-11-30: each dead id was mapped to its bug by sha256 of its pre-archive absolute path (controls [[2026-11-26-bl-16-worktree-activation-diverges-memory-set-and-sub:BL-16]] and [[2026-11-26-bl-38-the-librarian-guard-is-blind-to-any-artifact-whose:BL-38]] matched their known keys), and the prose of the five rows now cites the key; the old id stays in the fenced block as the record. The bugs are in docs/issues/archive/, not in the box `bugs`; the `Bug:` lines already cited them.

**`legibility-backlog` (106 params entries) is dormant:** its writers `legibility_scan` and `audit_doc_refs` are refused (E7b-2 R5, bug `2026-11-25-legibility-scan-and-audit-doc-refs-keep-their-state-as-augmentation`). It needs its own decision (box, or retire the feature in E8).

**Other repositories** hold the same ledgers (stefanini `claim-decay` with 29 entries, mirela, researcher, whatsapp, PFA and a personal home). They migrate with the E8 migration run, not here.

**Comments that cite the old paths** stay (E7b-2 policy: living documents only): `append_entry.rs` ledger-recipe tests, `adapter.rs`, `find.rs`, `format.rs`, `severity.rs`, `librarian_guard.rs` fixtures, and dated trackers and plans.

**Triage 2026-12-08 (verified at the bytes).** Unchanged: the six sidecars still exist under `docs/augmentations/` and all six still hold `entry_collection`; four of them (`fable-tuning-findings`, `fable-tuning-tasks`, `structural-debt-refactor`, `tracker-management-redesign`) still tell a session to run `append_entry`. Their documents are in `docs/trackers/archive/`. The five dead `Bug:` ids were repaired on 2026-11-30 (see above). `legibility-backlog` and the other repositories were not re-read.
