---
kind: entry
status: dropped
title: 'Tracker lifecycle: Pinned contracts (do not change without telling the identity session)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- Eight check names: entry_invalid, revisit_due, cited_target_closed, stream_all_terminal, collection_invalid, ledger_quiet, terminal_in_live_dir, orphan_entry (`checks::CHECK_NAMES`).
- `Finding` serializes internally tagged `{"check": "<name>", ...}`; nested enums snake_case, externally tagged. `CollectionInvalid.subject` is always a repo-relative file path.
- `Display for Finding` is one line, control characters escaped.
- `identity::index::DocInput` is the single document-input type (identity session's rule).

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
