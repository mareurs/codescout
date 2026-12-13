---
kind: entry
status: promoted
title: A write names the version it read, and a stale write is refused with the live version
closed: 2026-12-13
codescout: missing
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> validated codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:promoted_to codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 validated -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
promoted_to: knowledge/horizon/2026-12-13-optimistic-concurrency-for-codescout-writes-reads-return-a
retrieved: 2026-12-13
source: claude-artifacts/publish_version, edit_version, db_write
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `base_version`: "the version id this publish replaces — echo the version get_artifact or read_artifact returned … Rejected with a conflict if it no longer names the live version, so concurrent edits are never silently overwritten." `db_write`: "Every op on a document that already exists, delete included, needs ifVersion." The pages guide: "never retry with the new version and your old content".

**Pattern:** optimistic concurrency. A read returns a version; every write echoes it; the server refuses a write whose version is no longer live, and the refusal names the live one. The agent must re-read and redo the change, not resend. Claude Code's own `Edit` keeps the same rule in the harness: it refuses an edit of a file that was not read first.

**codescout:** missing. `grep` for `if_version|expected_sha|base_sha|base_version|expect_hash|if_match` in `src/**/*.rs` found 0 matches on 2026-12-13. `edit_file` and `box edit` anchor on `old_string`, not on a version, so two sessions of this shared checkout can each write over the state the other read.

**Promoted to:** [[2026-12-13-optimistic-concurrency-for-codescout-writes-reads-return-a]]

## Closed

Operator marked it on 2026-12-13; promoted to the horizon idea [[2026-12-13-optimistic-concurrency-for-codescout-writes-reads-return-a]].
