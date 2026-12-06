---
kind: entry
status: dropped
title: cutover export rewrites relative links to wikilinks in skills and READMEs, and breaks their tests
closed: 2026-12-06
created: 2026-11-28
entry_kind: lesson
log:
- '2026-11-28 open created codescout:9d8e9cfc-218b-433f-bfe5-3d547c06d7c4'
- '2026-12-06 open -> dropped codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

**What happened:** On 2026-11-28 `cutover export` edited 84 files of claude-plugins. In 17 outside `docs/` it turned `[references/mapping.md](references/mapping.md)` into `[[mapping]]` (skills, READMEs, spike READMEs). Two suites went red (`migrating-trackers.test.sh`, `spec-drift.test.sh`: "links a reference"), and `[[...]]` in a skill no longer gives the agent a path to `Read`; a README link to `harnesses/pi/README.md` no longer renders on GitHub.

**What I did:** Ran the affected suites before committing, restored the 17 files, committed the 67 files of `docs/` only, then `apply` ran clean.

**Lesson:** After `export`, split the changed paths by directory. Commit `docs/`; restore a skill, README or file that code reads, and decide it separately. The export lists them in `edited_code_read`. Run the suites that name those files before the commit.

## Closed

`cutover export`, which turned relative links into `[[key]]`, is deleted on branch e8-6 (`d61a68179`).
