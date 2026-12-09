---
kind: entry
status: dropped
title: Drop companion compression-reminder once server-instructions survive compaction
closed: 2026-11-28
created: 2026-05-23
entry_kind: hookify
status_since: 2026-05-23
archived: 2026-11-28
---

### H-4 — Drop companion compression-reminder once server-instructions survive compaction

**Pattern (original framing):** the companion `SessionStart` hook duplicates Iron Laws content already canonical in `src/prompts/source.md::server_instructions`. Multiple copies in context — three by [[codescout-usage-frictions-2026-q2:U-4]]'s count — looked like drift ([[codescout-usage-frictions-2026-q2:U-5]], [[codescout-usage-frictions-2026-q2:U-6]]), token bloat, and an inversion of "canonical is the source of truth."

**Confirming data (preserved for history):**
- **[[codescout-usage-frictions-2026-q2:U-4]]** (triplication: canonical + companion + buddy).
- **[[codescout-usage-frictions-2026-q2:U-5]]** (compression-reminder dropped the bounded-LHS carve-out for Law 3 — derived surface lost precision).
- **[[codescout-usage-frictions-2026-q2:U-6]]** (compression-reminder cited stale tool names — derived surface drifted faster than canonical).

**Status:** **wontfix — measurement disproved the original predicate (2026-05-23).**

Per `docs/architecture/mcp-channel-caps.md`, the canonical `server_instructions` is delivered ONCE at MCP `initialize` and capped at ~2 KB. After `/compact`, the client does not re-send `initialize`; it reuses the existing session, so the initial response is **not re-served**. The summarized post-compact context contains only whatever the harness compressed.

That makes the companion compression-reminder load-bearing as the **post-compact safety net** — the SessionStart hook re-fires on resume, restoring the Iron Laws in a compact-friendly bullet form. Dropping it would leave the post-compact model without a tool-rules anchor.

**Revised verdict:** keep the companion compression-reminder. The triplication identified in [[codescout-usage-frictions-2026-q2:U-4]] is correctly layered defense, not redundancy. To prevent drift between the three copies, **[[codescout-pika:H-3]] now provides the lint** (companion-surface tool-name check, shipped codescout:257d1236) — drift in the companion copy surfaces as a CI failure rather than silent inconsistency.
