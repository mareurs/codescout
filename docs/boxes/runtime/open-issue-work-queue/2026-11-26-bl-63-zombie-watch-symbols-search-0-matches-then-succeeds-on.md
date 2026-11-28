---
kind: entry
status: done-archived
title: 'BL-63: ZOMBIE WATCH: `symbols` search 0-matches then succeeds on retry'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-63
**Task:** ZOMBIE WATCH: `symbols` search mode 0-matches then succeeds on retry
**Status:** done-archived
**Status note:** **done-archived** 2026-09-24 — bug is `fixed` + archived. Bug A was fixed in `b2344aab`. Bug B's path-scoped mechanism (the same rust-analyzer `null`) was fixed in `e26da0b2`, patch-id `65ab673b…`; that branch now warns on a zero it cannot vouch for.
**Bug:** [[2026-07-18-symbols-overview-include-body-ignored-and-search-flake]]
**Phase:** 3

### BL-63 — ZOMBIE WATCH: `symbols` search 0-matches then succeeds on retry

**Status:** done-archived — 2026-09-24. **Valid:** dated 2026-09-24

`docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md` (`bf02ad346f61bf00`), `status: fixed`. Bug A was fixed in `b2344aab`. Bug B recurred six times on the path-scoped branch on 2026-09-24, from the same rust-analyzer `null` as [[2026-11-26-bl-61-zombie-watch-references-answers-a-warming-lsp-with:BL-61]]. It was fixed in the same commit, `e26da0b2`: the path branch now records files it could not read, and a zero carries a `completeness_warning` naming them. The follow-up on other `document_symbols` callers is also done (`ad23c2f0`): of five sites, the glob and single-file overviews were fixed, the single-file one being a regression from `e26da0b2`, and three were found already honest.
