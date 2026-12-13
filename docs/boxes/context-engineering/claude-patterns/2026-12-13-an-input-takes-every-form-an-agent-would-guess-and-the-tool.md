---
kind: entry
status: open
title: An input takes every form an agent would guess, and the tool says which ones
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/get_artifact, db_query
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `get_artifact` `slug`: "The artifact's slug (UUID) or claude.ai link." `db_query` `orderBy`: "a field name (ascending), the name with a leading - (descending), or {field, direction}". `op`: `==`, `eq`, `<`, `lt` and the rest.

**Pattern:** lenient input. The tool accepts both spellings rather than refusing one.

**codescout:** has as a rule: IRON LAW 6 in `CLAUDE.md` ("Lenient. Do what the agent meant"). `symbols` infers exact or substring mode from the value, and `exact` overrides it.
