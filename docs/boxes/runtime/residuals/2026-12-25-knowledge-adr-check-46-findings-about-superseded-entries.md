---
kind: entry
status: open
title: 'knowledge/adr check: 46 findings about superseded entries became visible with e5fcf068e and are not repaired'
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-25
---

**What is left:** `codescout box knowledge/adr check` reports 45 F8 (a document cites one of the 3 superseded entries) and one F1 (`2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` is a proposal closed as `superseded`). Before e5fcf068e the script never saw a superseded entry.

**Do:** in a living document, point the citation at the successor. More than half of the 45 are in probe records and archives, which record what was read then: decide whether those paths join the evidence list of `docs/boxes/knowledge/adr/scripts/check.py`, instead of editing records.

**Done when:** the check prints no F8 for a record, and none for a living document.
