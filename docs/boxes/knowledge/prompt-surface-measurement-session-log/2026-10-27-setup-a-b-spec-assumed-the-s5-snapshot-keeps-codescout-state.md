---
kind: entry
status: done
title: Setup A/B spec assumed the S5 snapshot keeps `.codescout/` state; S5's task builder removes it at every depth
closed: 2026-10-27
created: 2026-10-27
entry_kind: friction
status_since: 2026-10-27
archived: 2026-12-01
---

## F-52 — Setup A/B spec assumed the S5 snapshot keeps `.codescout/` state; S5's task builder removes it at every depth

**Valid:** dated 2026-10-27
**Status:** fixed

**Observed:** The first draft of `docs/superpowers/specs/2026-10-27-codescout-setup-ab-design.md` (branch `research/setup-ab-eval-20261027`, commit before `f56419866`) had leakage gate 3 say "codescout state in the snapshot is the state at the task's parent commit". It also left "does S5 replace the repository CLAUDE.md?" as an open question. Reading `claude-plugins/effort-steering/spikes/s5/build-task.mjs` (lines 13–14 and 63) showed that `buildTask` removes `CLAUDE.md`, `AGENTS.md`, `.claude/`, `.codescout/` and `.buddy/` at every depth. It then writes the tool-neutral `task-claude.md.tmpl`.

**Cost if missed (med):** The spec would have promised that the `cs` arm sees project memories and trackers, which the reused task builder removes. A null result could then have been read as "memories do not help", although no arm had them.

**Fix:** Gate 3 now states the removal and its consequence. Project-memory value is moved out of scope (§ 9 item 1), and the CLAUDE.md question is closed by gate 3.

**Rests on:** `build-task.mjs:13-14,63,228-231` and `task-claude.md.tmpl`, read 2026-10-27.

**Index row:** | F-52 | Setup A/B spec assumed the S5 snapshot keeps `.codescout/` state; S5's task builder removes it at every depth | fixed |
