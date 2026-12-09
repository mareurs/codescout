---
kind: entry
status: done
title: Read wire duplication as source duplication — the `workspace` param is injected once, not authored 24×
closed: 2026-08-18
created: 2026-08-18
entry_kind: friction
status_since: 2026-08-18
archived: 2026-12-01
---

## F-2 — Read wire duplication as source duplication — the `workspace` param is injected once, not authored 24×

**Observed:** 2026-08-18, prompt-surface audit, immediately after presenting the baseline measurement to the user.

**When:** Ranking compaction targets. I had dumped the live `tools/list` payload and run a duplicate-detector over every property description.

**Expected (what I asserted):** The `workspace` param's 225-char description appears verbatim on 24 tools — 5,400 chars, 5,175 of them redundant, "8.8% of all schema bytes, deletable by mechanical means alone". I ranked it as recommendation #2: *"mechanical, no eval needed, no judgment involved"* and *"a free 5.2 KB with zero eval risk"*.

**Got (scouted reality):** There is exactly **one** copy in the source. `src/server.rs:1024-1026` calls `CodeScoutServer::inject_workspace_param` for every tool whose `pinnable()` returns true, and that function (`src/server.rs:496-508`) inserts a single hard-coded `json!` block into the advertised schema at `list_tools` time, idempotently. The source is already DRY; the duplication is a property of the MCP wire format, where every tool carries its own complete schema.

**Probable cause:** I measured the generated artifact and inferred the shape of its generator. The measurement was correct — the bytes are genuinely paid 24× per request — but "duplicated" and "authored 24 times" are different claims, and only the second licenses "dedupe it".

**Consequence for the plan:** the remedy changes character entirely. There is nothing to deduplicate. The only lever is shortening the one shared string, which trades clarity on 24 tools for ~165 chars × 24 ≈ 3,960 chars — a content judgement with an eval cost, not a free mechanical win. A second, better lever the misread hid completely: audit which tools actually need `pinnable()`, since the cheapest byte is the one not injected.

**Workaround:** Re-ranked before any edit was made. `pinnable_tools_advertise_workspace_param` only asserts the property is present, so shortening the string will not break the gate.

**Severity:** med — no wrong edit shipped, but the recommendation reached the user with a confidence ("zero risk", "mechanical") the evidence did not support, and it would have produced a subagent brief with no valid implementation.

**Status:** fixed-verified — corrected before any edit; the generator is read and cited above.

**Fix idea / Pointer:** Cross-cutting lesson filed as [[reconnaissance-patterns:R-106]] in `docs/trackers/reconnaissance-patterns.md`. Counterfactual recorded as [[knowledge-log-prompt-surface-compaction-session-log:W-1]].

**Index row:** | F-2 | 2026-08-18 | med | self-friction | fixed-verified | Read wire duplication as source duplication — the `workspace` param is injected once, not authored 24× |
