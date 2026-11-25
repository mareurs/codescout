---
kind: entry
status: open
title: 'SRI-3: Name System B: librarian as a second product'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-3
**Task:** Name System B: librarian roadmap, hazard register, release checklist
**Status:** open

## SRI-3 — Name System B: librarian as a second product

**Why:** the librarian is now half the codebase and drifting toward a general agent-memory substrate. Its hazards (machine-local state, id-by-path, augmentation foot-guns) ride codescout's roadmap and release discipline, where they don't fit.

**Shape:** conceptual split first — own roadmap section, own hazard register, own release checklist (catalog migration story per release). Physical crate split only if/when warranted.

**Acceptance:** a librarian roadmap + hazard register exists and is referenced from `docs/ROADMAP.md`; release docs carry a librarian-specific checklist.
