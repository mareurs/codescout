---
kind: entry
status: done
title: get_guide serves an unlisted internal topic by exact name; step 2 of the box-first refactor removes that door
closed: 2026-11-28
created: 2026-11-25
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
- '2026-11-28 open -> done codescout:anonymous'
source: docs/superpowers/specs/2026-11-25-get-guide-box-first-design.md, operator decision 2026-11-25
status_since: 2026-11-28
---

**Decision (operator, 2026-11-25).** Step 1 of the box-first `get_guide` refactor lists only `box` and `scribe` (listing, schema enum, description), but `get_guide("<internal topic>")` by exact name still returns its body. It is a transition: automatic delivery still labels its blocks `<!-- auto-injected get_guide('<topic>') ... -->`, and three pull-only topics (`librarian-runtime`, `error-handling`, `iron-laws-detail`) have no other way in.

**What is open.** The unlisted door is a second way to reach a text, against Iron Law 1. Remove it.

**What would close it.** Step 2 (automatic delivery) decides the fate of each internal topic. Then `get_guide` refuses every non-public name with the unknown-topic reply that lists the public set, and a test pins that refusal.

## Closed

Explicit get_guide dispatch shares its public-topic list with the schema and listing on experiments at d7822c29f. Internal names produce a recoverable error listing box and scribe. The contract test covers the compiled private topics and the three retired pull-only names; the guide-delivery tests and both full Rust lanes passed. Automatic guide delivery and the existing Librarian resource stay available. Audit A-60 records the isolated MCP checks.
