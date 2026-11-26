---
kind: entry
status: open
title: The manual page of tracker migration documents a mapping target the binary does not use
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
status_since: 2026-11-25
---

**What happened:** `docs/manual/src/concepts/tracker-migration.md` (section "Sources and target") describes `target.lifecycle` (`ledgers`, `streams`, `temp`) and `target.key`. The planner tests in `src/librarian/tracker_migration/plan/tests.rs` and the skill use `[target] box = "..." lifetime = "ledger"`. The skill says "where this page and the binary differ, the binary and the manual win", but here the two disagree.

**Cost:** an agent that follows the manual writes a mapping that `apply` refuses. I used the skill's form and did not test the manual's form.

**Wanted:** one description, generated from the mapping struct, so that the page cannot drift.
