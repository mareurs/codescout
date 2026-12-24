---
kind: entry
status: done
title: 'e7b-2: the E7b measure counted params ledgers and missed the internal callers that write params'
closed: 2026-12-24
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the E7b design measured live params writes by ledger (two in November) and by writer tool (three, then five after the recon of 2026-11-25). Task 3 of E7b-2 found two more writers: `legibility_scan` and `audit_doc_refs` call `create::call` and `augment::call` with `params` themselves. Sixteen tests (`legibility_scan::tests` 9, `audit_doc_refs::tests` 5, `audit_doc_refs::legacy_id_tests` 2) failed once the refusal landed.

**What I did:** asked the operator; the ruling is R5 of the plan (refuse, bug for E8, `2026-11-25-legibility-scan-and-audit-doc-refs-keep-their-state-as-augmentation`).

**Worth keeping:** before a plan refuses a write path, grep the callers of the write function inside the crate (`references` on `augment::call`, `create::call`), not only the tools the registry lists. The pre-flight scan checks plan text against plan text; it cannot find a caller the plan never names.

## Closed

The work it describes has ended. Params writers are gone. (src/librarian/catalog/ no longer exists (e6b8d3df1); bug 2026-11-25-legibility-scan... status fixed)
