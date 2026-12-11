---
kind: entry
status: fixed
title: legibility_scan and audit_doc_refs keep their state as augmentation params, which codescout no longer writes
closed: 2026-12-11
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: high
status_since: 2026-12-11
---

**Summary:** `librarian(action="legibility_scan")` (`src/librarian/tools/legibility_scan/mod.rs:419-437`, `:484-487`) and `librarian(action="audit_doc_refs")` (`src/librarian/tools/audit_doc_refs/mod.rs:1095-1127`, `:1191-1196`) create a tracker (`docs/trackers/legibility-backlog.md`, `docs/trackers/doc-ref-audit.md`) with `create::call` and write its state with `augment::call(params …)`. E7b-2 (2026-11-25) refuses every params write, so both features return the refusal and write nothing.

**Why it was missed:** the E7b spec measured the live params writes by ledger (two ledgers in November) and listed three writer tools. It did not list the internal callers that write params on their own behalf. Recon entry: `2026-11-25-e7b-2-the-params-refusal-list-misses-doc-update-with-patch` (the writer list); this bug is the second miss of the same kind.

**Facts read (2026-11-25):** both features are described as experimental (`docs/manual/src/concepts/audit-doc-refs.md`, `docs/manual/src/experimental/index.md`). `doc-ref-audit.md` (12 lines) has had no real change since 2026-08-16; `legibility-backlog.md` (219 lines) only mass moves since 2026-11-23.

**Operator decision (2026-11-25):** refuse, no bypass. The success tests of both features are deleted and one test per feature pins the refusal. The code, the CLI (`src/cli/audit_doc_refs.rs`) and the manual stay.

**Open for E8:** each feature needs a new home for its state (a box) or its removal. Until then the manual must say they do not run.

## Now

The public scans return results directly. The audit reports the retired `emit_tracker` and `tracker_id` keys in `ignored_params` (`aeaed7256`). The legibility scan ranks by default and refuses `write=true` (`6040215db`). The audit directs readers of capped results to the source file or a narrower `paths` argument (`82153d2b9`).

The audit's unreachable tracker writer, merger, render template and private lookup helper have now been removed. The JSON keys `tracker_id` and `tracker_path` remain present with null values. Existing tracker documents were untouched. The historical design links to the current audit documentation.

`./scripts/gate.sh --check` passed in both Rust configurations. The tests verify audit output and write-lock behavior, the ignored legacy keys and explicit null values, and the legibility ranking and write refusal.

## Fix provenance

- **SHA:** `6040215dbb0231d51023fd2827fabc3a8af5f5cf` (`experiments`)
- **patch-id:** `b39c552a770379cc581fb946f8b5f38478c668f2`
- **SHA:** `aeaed725661e47bb6c52abb134256121506451dd` (`experiments`)
- **patch-id:** `ca66767fc67f69ab8458c3c8d6f1a39cc0d222a6`
- **SHA:** `82153d2b9d63159ff6087572612dd334aba40561` (`experiments`)
- **patch-id:** `2dcdfae1cc8e162d0779bd0239f11dd9e84c9b40`
- **SHA:** `8596e56bed6b8bac23931aaa1018b7f91fdf9eba` (`experiments`)
- **patch-id:** `92eeabe39aa877788fead982bbb02e6fd2e68dcc`

## Closed

Tracker persistence has been retired from these scans. The audit returns findings without a tracker write, and the legibility scan returns its ranking and refuses an explicit write. The full gate passed on `8596e56be`, including the compatibility and read-only regression tests in both Rust configurations.
