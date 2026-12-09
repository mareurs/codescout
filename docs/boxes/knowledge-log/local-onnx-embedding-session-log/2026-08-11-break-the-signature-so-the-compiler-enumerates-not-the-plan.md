---
kind: entry
status: validated
title: Break the signature so the compiler enumerates, not the plan author
closed: 2026-08-11
created: 2026-08-11
entry_kind: win
status_since: 2026-08-11
archived: 2026-11-28
---

## W-1 — Break the signature so the compiler enumerates, not the plan author

**Pattern:** when threading a new input through a widely-called constructor, change the signature rather than adding an optional variant. Every call site then fails to compile until someone decides what to pass.

**Counterfactual:** my brief's table listed 7 call sites. The compiler surfaced 14; a later review found 18. With an optional second constructor, the 7 I missed would have silently kept env-only behaviour — including `sync_project`, the CLI the session-start hook invokes, which is exactly the site that shipped dead in the index-state-sidecar incident this project already records.

**Impact:** high. **Status:** validated.

**Index row:** | W-1 | 2026-08-11 | high | Break the signature so the compiler enumerates the call sites instead of the plan author | My brief listed 7; the compiler found 14; a later review found 18. Seven sites would have silently kept env-only behaviour | validated |
