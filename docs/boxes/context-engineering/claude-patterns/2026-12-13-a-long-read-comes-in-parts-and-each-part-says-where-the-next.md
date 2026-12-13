---
kind: entry
status: open
title: A long read comes in parts, and each part says where the next one starts and what a part may not be used for
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/read_artifact, db_query
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `read_artifact`: "read it in parts with offset and limit, which count lines; next_offset says where the next part starts. A part is a piece of the document: never send one to publish_version as the whole page." `db_query`: "A sorted query (orderBy) returns one page … with an empty nextCursor".

**Pattern:** paging with an explicit continuation, plus a guard on misuse: the tool says what a part is not.

**codescout:** has for the continuation: the `references` schema says "overflow.next_offset says where to go on", and `read_file` says "Large output → @file_* buffer". The misuse guard (a part is not the whole) is unverified.
