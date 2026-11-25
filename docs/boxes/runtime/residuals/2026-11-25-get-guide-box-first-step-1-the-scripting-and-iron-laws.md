---
kind: entry
status: open
title: 'get_guide box-first step 1: the scripting and iron-laws-detail guides lost their last advertised pointer'
created: 2026-11-25
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
source: final review of feat/get-guide-box-first-20261125, 2026-11-25
status_since: 2026-11-25
---

**What is open.** Step 1 of the box-first `get_guide` refactor removed the `## Deeper guidance` list from the server slice and the topic names from the `get_guide` description. `scripting` (the only teaching surface of `codescout py`) and `iron-laws-detail` are now reached only by `get_guide("<name>")`, and no advertised text names them. The reviewer found no remaining agent-facing mention of `codescout py`.

**Decision taken.** The two pull-only reasons in `PULL_ONLY_GUIDE_TOPICS` now say so. The discoverability itself is the operator's call; step 2 (automatic delivery) decides the fate of every internal topic.

**What would close it.** One of: a line for `codescout py` in the server slice or the project system prompt (README rule 11: a pointer acts from the system prompt), a `codescout box`-style self-teaching entry for it, or a recorded decision that it is not needed.

**Deferred minors of the same review** (each cheap, none urgent): `iron-laws-detail.md` still tells an agent to name the `get_guide` topic a subagent should call; the Short-shape hint in `src/tools/core/guide_emit.rs` still sends a subagent to `get_guide("project-activation-bootstrap")`; a subagent without the companion's principal stamp marks the parent's box card seen; the ledger key `box` has no owner in `owns_guide_key`, so `every_live_ledger_key_has_a_registered_owner` misses it; the stamp does file I/O while the ledger mutex is held.
