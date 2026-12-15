---
kind: entry
status: open
title: 'F-5: two ways to file a friction in this repo (scratch friction vs frictions note) - operator ruling needed before the companion release'
created: 2026-12-15
entry_kind: note
log:
- '2026-12-15 open created codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
status_since: 2026-12-15
topics:
- scratch-box
---

Decision owed by the operator, found by the final review of the scratch plan/friction/residual feature (merged to experiments, d1c5fdcb1; companion bb8e854c on claude-plugins main; nothing pushed or released).

The conflict: codescout CLAUDE.md says "File a friction at once ... codescout box frictions note" and the reconnaissance skill routes tool frictions to quality/frictions. The companion SessionStart text (codescout-companion/hooks/scratch-pointer.mjs) now tells every session to file a `friction` with `codescout box scratch add --kind friction`, which the next root view promotes to quality/frictions. An agent in this repo gets both instructions and can file twice; the duplicate-title check catches only identical titles. The feature spec (docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md) has the Anti-goal that a friction is filed once, in the scratch box, and IRON LAW 1 (one model and one method per job) says the same.

Options: (a) CLAUDE.md and the reconnaissance skill say: file a scratch friction, it is promoted; (b) the start text leaves out this repository (or frictions where quality/frictions is already the live inbox); (c) keep both and accept duplicates. The reviewer asked for a ruling before the plugin is released.

Also open before release: install the binary before the companion plugin; the Step 6 measurement with three fresh sessions is not done.
