---
kind: entry
status: inbox
title: session-bridge list_sessions shows a generated name, not the session title, so the owner of a plan cannot be found from the list
tags:
- session-bridge
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
session: ef7129b4-315f-48f6-a643-7d5ac9b2c3e3
severity: low
status_since: 2026-11-24
tool: list_sessions
---

**What happened:** I needed the live session that owns the identity E6/E7/E8 plan. `list_sessions` returned seven rows named `codescout-00`, `-8f`, `-66`, `-74`, `-33`, `-98`, `-7a`, with harness, status and `cwd`. The `cwd` of every row is the launch directory (the main checkout), so it says nothing about the work. The row of the owner (session `71d13fb6-69a1-4c81-a031-75bc3b531573`, `codescout-7a`, idle) did not show its title, which the session calls "Ledger refactoring plan status". Nothing in the list tied that row to the plan.

**What it cost:** one `ask_session` to the wrong session (`codescout-74` answered "do not know"; about 0.013 USD billed to its profile), and one repo-wide `post_notice` (236) that every other session must filter. The operator then gave me the owner's session id by hand.

**What I did:** guessed a target, posted a broadcast, and waited. The `coordinating-sessions` skill says to ask the session because `cwd` is not occupancy, but it gives no way to learn which session to ask.

**Worth keeping:** `list_sessions` should print the session title next to the generated name, and the skill should say that the title is the field to match a topic against. The plugin is `session-bridge` in the claude-plugins repository. That repository has no box, so this inbox is where the finding is filed.
