---
kind: entry
status: open
title: Carry the project map in the activate and onboarding responses, or recompute the instructions after a project switch
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
source: onboarding generated-map branch, final review (I4)
status_since: 2026-12-01
when: next
---

**What exists today:** the map is part of the instructions, which are fixed for the conversation (`src/agent/mod.rs`, `project_status`). It reaches the tool-response block only when it overflowed the persistent channel. After `workspace(activate)` to another project the instructions keep the first project's map, and no tool returns the map later. The overflow decision at the first response is recomputed from a fresh `project_status`, so it can disagree with what the instructions carried. The plan's Task 5 did not build the map in the `onboarding` and `activate` responses (`docs/superpowers/plans/2026-12-01-onboarding-generated-map.md`, "Execution notes"); the design now says so.

**What is missing:** a way for an agent that switched project, or that onboarded one, to see that project's map without a restart.

**Idea:** either the `activate` and `onboarding` responses carry the map of the project they act on, or the instructions are recomputed after a project switch. The first is the smaller change; the second also fixes the other status segments.

**Done when:** after `workspace(activate)` to a second project the agent can read that project's map in one call, with a test on the response.
