---
kind: entry
status: blocked
title: Activate post-S2 KG path_delivery enrichment in emitters.rs once S2 reaches 150/150
created: 2026-12-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-24 open created codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
revisit_by: 2027-01-15
source: docs/superpowers/specs/2026-12-24-knowledge-graph-design.md
status_since: 2026-12-28
---

**Goal:** Flip `S2_KG_DELIVERY_ENABLED` in `src/librarian/kg/delivery.rs` and wire `plan_kg_path_delivery` (hard `<= 2,048 B` tiered budget: active conflicts + live peer `overlay.db` collisions > symbol-matched laws/ADRs > 1-hop `rests_on` ADRs > file-level specs/plans) into `src/engines/emitters.rs` / `src/cli/boxes/at.rs` once pre-registered S2 (`2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit`, target ~2027-01-10) hits 150/150 or is closed by the operator.

**Revisit when:** S2 reaches 150/150 or operator closes S2.
