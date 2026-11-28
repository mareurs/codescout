---
kind: entry
status: done
title: 'SRI-8: Advertise `graft`''s required params'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-8
**Task:** Advertise graft's required params (from_id/into_id) in the artifact schema
**Status:** done
**Notes:** DONE 2026-09-01, fix 6894b67d (patch-id 3cb9bc68a685c46252388dc21a3dd8d7beff9098). +393 chars surface (54,583->54,976). Bug archived as [[2026-09-01-graft-requires-two-params-the-schema-never-advertises]], cluster/declared-not-wired

## SRI-8 — Advertise `graft`'s required params

**Why:** `artifact(action="graft")` is advertised in the action enum (`src/librarian/tools/artifact.rs:35`) but its two required params are not in the schema. `src/librarian/tools/graft.rs:10-11` declares `Args { from_id: String, into_id: String }`; neither appears among `artifact`'s 53 advertised properties, verified against the live wire. Measured in `usage.db`: **1 attempt, 1 failure** (`missing_required_param`). The action is unusable as advertised.

**Shape:** add `from_id` / `into_id` to `input_schema` in `src/librarian/tools/artifact.rs`, action-labelled like their siblings (`src_id`/`dst_id` for `link`, `new_rel_path` for `move`).

**Acceptance:** [[2026-11-25-sri-9-action-schema-guard-required-params-must-be-advertised:SRI-9]]'s guard goes green on `graft` without its `required()` helper supplying the params out-of-band; a live `artifact(action="graft")` with no params errors naming both fields, and both appear in `tools/list`.
