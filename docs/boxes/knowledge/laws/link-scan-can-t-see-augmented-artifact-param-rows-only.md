---
kind: entry
status: in-force
title: link_scan Can't See Augmented-Artifact Param Rows (Only Markdown Headings)
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- `link_scan`'s definition detector (`src/librarian/tools/link_scan/extract.rs::def_re`) only recognizes `## TOKEN — title` markdown headings.
- Entry-tokens that exist only as structured rows in an augmented artifact's `params` (e.g. `tool-usage-patterns.md`'s `T-N` rows) always report as `dangling`. This is an architectural boundary, not a bug; no fix planned.
- Confirmed 2026-07-05: a sample of dangling tokens was mostly `T-N` rows of one augmented tracker. Do not re-investigate them in a dangling-triage pass.
