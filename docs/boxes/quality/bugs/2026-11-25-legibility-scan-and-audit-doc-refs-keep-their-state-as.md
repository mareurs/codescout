---
kind: entry
status: open
title: legibility_scan and audit_doc_refs keep their state as augmentation params, which codescout no longer writes
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: high
status_since: 2026-11-25
---

**Summary:** `librarian(action="legibility_scan")` (`src/librarian/tools/legibility_scan/mod.rs:419-437`, `:484-487`) and `librarian(action="audit_doc_refs")` (`src/librarian/tools/audit_doc_refs/mod.rs:1095-1127`, `:1191-1196`) create a tracker (`docs/trackers/legibility-backlog.md`, `docs/trackers/doc-ref-audit.md`) with `create::call` and write its state with `augment::call(params …)`. E7b-2 (2026-11-25) refuses every params write, so both features return the refusal and write nothing.

**Why it was missed:** the E7b spec measured the live params writes by ledger (two ledgers in November) and listed three writer tools. It did not list the internal callers that write params on their own behalf. Recon entry: `2026-11-25-e7b-2-the-params-refusal-list-misses-doc-update-with-patch` (the writer list); this bug is the second miss of the same kind.

**Facts read (2026-11-25):** both features are described as experimental (`docs/manual/src/concepts/audit-doc-refs.md`, `docs/manual/src/experimental/index.md`). `doc-ref-audit.md` (12 lines) has had no real change since 2026-08-16; `legibility-backlog.md` (219 lines) only mass moves since 2026-11-23.

**Operator decision (2026-11-25):** refuse, no bypass. The success tests of both features are deleted and one test per feature pins the refusal. The code, the CLI (`src/cli/audit_doc_refs.rs`) and the manual stay.

**Open for E8:** each feature needs a new home for its state (a box) or its removal. Until then the manual must say they do not run.
