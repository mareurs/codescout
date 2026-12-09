---
kind: entry
status: done
title: '400k of context with no tracker or librarian use'
closed: 2026-08-23
created: 2026-08-23
entry_kind: friction
status_since: 2026-08-23
archived: 2026-12-01
---

## F-6 — 400k of context with no tracker or librarian use

**Valid:** invariant
**Status:** fixed

**Observed:** user observation, and correct. Across roughly 400k of context this
session produced two bug files but zero session-log entries, and never queried the
librarian until prompted — despite the work being exactly what these surfaces
exist to capture (measurements that decay, mechanisms worth citing later).

**Consequence:** [[knowledge-log-prompt-surface-measurement-session-log:F-1]] through [[knowledge-log-prompt-surface-measurement-session-log:F-5]] were all reconstructed at the end from
conversation memory rather than logged on notice, which is the failure mode
CLAUDE.md's capture-on-notice rule exists to prevent. Two of them ([[knowledge-log-prompt-surface-measurement-session-log:F-3]], [[knowledge-log-prompt-surface-measurement-session-log:F-4]]) were
already bug-filed; the other three would have been lost at compaction.

**Second-order:** the librarian query that eventually ran (`augmented=true`) is
what exposed [[knowledge-log-prompt-surface-measurement-session-log:F-4]]. Querying the catalog is not only bookkeeping — it is a
diagnostic. The tracker discipline would have surfaced a repo-wide defect hours
earlier.

**Index row:** | F-6 | 400k of context with no tracker or librarian use | fixed |
