---
kind: entry
status: open
title: 'prompt text in the box: a migration skill, and the claude-plugins skills in the composition box'
created: 2026-12-14
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-14 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

Two directions from the operator (2026-12-14), both after the prompt-text-in-the-box migration ([[2026-12-14-prompt-text-in-the-box-follow-ups-after-the-2026-12-14]]).

**1. A skill for the migration.** The steps that moved a prompt file into the box (a data table of features and fragments, `scripts/prompt-text-to-box.py`, the byte dump before and after, `verify_migration.py`, the targeted suites, the gate) repeat for each file. The operator asks for a skill, possibly part of `codescout-companion:box-layout`. The scratchpad scripts `step4_add.py` to `step10_add.py` and `verify_migration.py` hold the working method; they are not in the repository.

**2. The skills of `claude-plugins` in this repository's composition box.** The skills (`codescout-companion/skills/*`, `buddy`, and the other plugins) are prompt text that a model reads, but they sit outside the graph, so no drift check and no `compose` covers them. The operator wants full visibility. It is blocked by [[2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another]]: an anchor cannot name a file of another repository, and `[[repo/key]]` writes no edge. The operator fixes the bug in another session; start this item after it.

**Open question for item 2:** copy the skills into this repository (two sources of truth) or anchor them where they are (needs the fix).
