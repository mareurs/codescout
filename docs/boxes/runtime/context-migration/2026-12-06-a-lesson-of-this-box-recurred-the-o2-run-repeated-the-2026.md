---
kind: entry
status: blocked
title: 'a lesson of this box recurred: the O2 run repeated the 2026-11-28 skill-link breakage because no one read the box before the exports'
created: 2026-12-06
entry_kind: friction
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator plans another migration run
status_since: 2026-12-17
---

**What happened:** `2026-11-28-cutover-export-rewrites-relative-links-to-wikilinks-in` (open, kind lesson) says: after `export`, restore skills, READMEs and files code reads, and run their suites before the commit. The O2 run (2026-12-05) exported claude-plugins again without reading it; the same two skill suites went red, a peer restored the files (`claude-plugins:8e22c1da`), and `cutover build` refused until `*/skills` left the key space (`claude-plugins:1256b74e`). The run's census and plan came from the E8 roadmap, which does not point at this box.

**Expected:** A session that starts a migration step reads this box's open lessons first.

**Lesson:** Before any export, apply, or other migration step, run `codescout box runtime/context-migration list --kind lesson` and apply the matching ones. Before exporting a repository whose file names another tool dictates (skills, mdBook sources), exclude that subtree in `.codescout/key-space.toml` and commit it first.

## Now

Narrowed 2026-12-17: `cutover` is deleted (`d61a68179`) and `*/skills` is excluded in the claude-plugins `.codescout/key-space.toml` (`1256b74e`). Still open: the `migrating-trackers` skill does not point at `codescout box runtime/context-migration list --kind lesson`. Waits on the operator: whether another migration run is planned.
