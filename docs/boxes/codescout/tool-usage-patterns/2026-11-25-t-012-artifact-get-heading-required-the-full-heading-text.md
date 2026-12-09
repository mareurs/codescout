---
kind: entry
status: recorded
title: 'T-012: `artifact(get, heading=)` required the full heading text, not a short id'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-012
**Tool:** artifact
**Verdict:** wrong-tool
**Session:** per-repo usage.db mining pass (backend-kotlin + codescout, 2026-07-01 to 2026-07-09)
**Summary:** 6 occurrences in backend-kotlin (heading='SI-20', headings=['SI-19','SI-20'], headings=['## SI-22','## SI-1'], heading='SI-29', heading='## SI-33') plus 1 in codescout: every heading query style against a numbered-section tracker (## SI-N — <long title>) missed, returning body_meta.heading_missing: true with no error. get.rs used a bespoke exact-match-only matcher instead of the shared, already-tested file_summary::resolve_section_range 4-tier fuzzy cascade that backs read_markdown/edit_markdown's documented 'fuzzy matched' heading= param — a prompt-surface consistency gap, not a caller error. See docs/issues/archive/2026-07-09-artifact-get-heading-exact-match-only.md. NOTE: no **Verdict:** line in the section.

### T-012 — `artifact(get, heading=)` required the full heading text, not a short id

Same mining pass found 6 occurrences in backend-kotlin (`heading="SI-20"`, `headings=["SI-19","SI-20"]`, `headings=["## SI-22","## SI-1"]`, `heading="SI-29"`, `heading="## SI-33"`) plus 1 in codescout, spanning a week — every heading query style against a numbered-section tracker (`## SI-N — <long title>`) missed, `body_meta.heading_missing: true`, no error. `get.rs` used a bespoke exact-match-only matcher instead of the shared, already-tested `file_summary::resolve_section_range` 4-tier fuzzy cascade that backs `read_markdown`/`edit_markdown`'s documented "fuzzy matched" `heading=` param — a prompt-surface consistency gap, not a caller error. See `docs/issues/archive/2026-07-09-artifact-get-heading-exact-match-only.md`.
