---
kind: entry
status: done
title: 'get_guide box-first step 1: the scripting and iron-laws-detail guides lost their last advertised pointer'
closed: 2026-11-27
created: 2026-11-25
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: final review of feat/get-guide-box-first-20261125, 2026-11-25
status_since: 2026-11-27
---

**What is open.** Step 1 of the box-first `get_guide` refactor removed the `## Deeper guidance` list from the server slice and the topic names from the `get_guide` description. `scripting` (the only teaching surface of `codescout py`) and `iron-laws-detail` are now reached only by `get_guide("<name>")`, and no advertised text names them. The reviewer found no remaining agent-facing mention of `codescout py`.

**Decision taken.** The two pull-only reasons in `PULL_ONLY_GUIDE_TOPICS` now say so. The discoverability itself is the operator's call; step 2 (automatic delivery) decides the fate of every internal topic.

**What would close it.** One of: a line for `codescout py` in the server slice or the project system prompt (README rule 11: a pointer acts from the system prompt), a `codescout box`-style self-teaching entry for it, or a recorded decision that it is not needed.

**Deferred minors of the same review** (each cheap, none urgent): `iron-laws-detail.md` still tells an agent to name the `get_guide` topic a subagent should call; the Short-shape hint in `src/tools/core/guide_emit.rs` still sends a subagent to `get_guide("project-activation-bootstrap")`; a subagent without the companion's principal stamp marks the parent's box card seen; the ledger key `box` has no owner in `owns_guide_key`, so `every_live_ledger_key_has_a_registered_owner` misses it; the stamp does file I/O while the ledger mutex is held.

## Closed

Decided A (operator, 2026-11-27): 675b30f20 adds one line about codescout py to .codescout/system-prompt.md, where a pointer acts (README rule 11); the server slice is untouched. Measured first in usage.db (2026-11-18 to 2026-11-27, 17618 sessions): 92 call:py calls in 92 sessions, 83 ok and 9 errors, all of them named project scripts and none inline; get_guide("scripting") was read 6 times in 5 sessions, and none of the 92 sessions read it. Shell use is logged as run_command (its command field): 73 calls with codescout py at the start of a command or after cd/&&, 15 of them with stdin, in 21 to 23 sessions; 3 of those sessions read get_guide(scripting). Native Bash calls are not in usage.db, so they are unmeasured. Re-measure after two weeks: count call:py sessions with and without the guide read. Still open from the same review, each cheap: iron-laws-detail.md tells an agent to name the get_guide topic for a subagent; the Short-shape hint in guide_emit.rs sends a subagent to get_guide("project-activation-bootstrap"); a subagent without the principal stamp marks the parent's box card seen; the ledger key box has no owner in owns_guide_key; the stamp does file I/O under the ledger mutex.
