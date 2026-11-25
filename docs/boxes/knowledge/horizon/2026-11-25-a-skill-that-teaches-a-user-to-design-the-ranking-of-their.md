---
kind: entry
status: open
title: A skill that teaches a user to design the ranking of their own box
created: 2026-11-25
entry_kind: idea
log:
- '2026-11-25 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
status_since: 2026-11-25
---

**The idea (operator, 2026-11-26):** a skill that teaches people how to write their own sorting mechanism for a box, based on what they need from it. The plan `docs/superpowers/plans/2026-11-26-box-list-ranks.md` gives boxes three readme keys (`rank`, `sink`, `hints`); this skill would teach a user or an agent to choose them for their own box instead of copying the bugs box.

**What it would cover (sketch, not decided):**
- Start from the decision the view serves ("which bug do I work next", "which decision needs review"), not from the fields that exist.
- Pick the fields that decide it and declare them as enums, in importance order, so `rank` can read them.
- Choose what sinks (statuses that are not worth working, like `zombie`) and which status needs a hint (`landed` → verify).
- Measure before and after: what the capped hot view shows, and whether the entries an agent would pick are in it (the bugs box case: 11 of 12 shown had no severity, 3 of 4 `high` were hidden).

**Depends on:** the `rank`/`sink`/`hints` keys shipping (spec `docs/superpowers/specs/2026-11-26-box-list-ranks-what-to-work-design.md`).

**Related:** [[2026-11-22-a-skill-for-box-design-and-onboarding]] chooses kinds, fields and statuses for a new box; the ranking may become one question of that skill instead of a skill of its own.

**When:** after that ships and one more box besides bugs uses it.
