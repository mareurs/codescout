---
kind: entry
status: done
title: Counting ToolContext's construction sites chose a task-local, and probing the transcript found the operator-message trap — both before the plan was written
closed: 2026-09-26
created: 2026-09-26
entry_kind: win
status_since: 2026-09-26
archived: 2026-12-01
---

## W-6 — Counting ToolContext's construction sites chose a task-local, and probing the transcript found the operator-message trap — both before the plan was written

**Observed:** 2026-09-26, the same pre-plan scout as the entry above.

**Pattern:** before putting per-call state on a struct every tool builds, **count its construction sites**, then look for a precedent that already chose not to.

**What the scout found:**
- `ToolContext { … }` is built as a bare struct literal at **226 sites in 54 files**. A per-call delivery sink added as a field would have touched all 54.
- `tokio::task_local!` `PEER_SERVE_DISPATCH` (`src/tools/core/types.rs`) is the precedent. Its doc comment argues exactly this case: *"Deliberately NOT a `ToolContext` field … A task-local scopes the fact to exactly the call it describes."*
- The plan scopes `DELIVERY_SINK` around `f()` inside `UsageRecorder::record_content`, which awaits `call_content` inline on the same task. That confines the change to 5 files.
- **A second find, from the same scout:** in session `3c5b02df`'s transcript, `type: "user"` entries were **167 tool results and 6 `isMeta` injections beside 12 real prompts**. A miner reading `type == "user"` as "the operator spoke" would have counted tool output as operator corrections, inflating the very quantity the go/no-go rests on. It is pinned in the plan's Review Focus 3, with tests in Tasks 5 and 8.

**Counterfactual:**
- Without the count, Task 2 would have been a 54-file change, mostly test fixtures, that a reviewer rejects or that ripples into peers' uncommitted work on this checkout.
- Without the transcript probe, the operator-caught count would have been inflated by tool results. It errs toward a false GO: every mis-read tool result becomes an "operator correction".

**Impact:** high

**Status:** validated

**Valid:** dated 2026-09-26

**Rests on:** `CLAUDE.md` § *Observer Blindness*, position 3 (make the correct path end in a safe state), applied to plan-writing: the scout runs before the shape is chosen, not after a reviewer rejects it.

---

**Index row:** | W-6 | 2026-09-26 | high | count a struct's construction sites before adding per-call state to it; probe the population a classifier will read before writing its filter | Task 2 would have been a 54-file change, and the miner would have counted tool results as operator corrections, erring toward a false GO | validated |
