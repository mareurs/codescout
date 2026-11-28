---
kind: entry
status: done
title: 'BL-10: audit_doc_refs reads bare comment markers as file paths'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-10
**Task:** `audit_doc_refs` reads bare comment markers as file paths
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-15-audit-doc-refs-classifies-comment-markers-as-paths]]
**Next:** DONE in 148aabe6 (narrow candidate: count non-empty segments, not slashes). Was ZOMBIE-OPEN until 2026-08-16 — code shipped four commits before the bug file's Fix section stopped saying 'Not implemented'; caught by a verify-open pass, archived to docs/issues/archive/2026-08-15-audit-doc-refs-classifies-comment-markers-as-paths.md. Broad candidate deliberately NOT taken: it risks Windows UNC paths (//server/share).

### BL-10 — audit_doc_refs reads bare comment markers as file paths
**done**
