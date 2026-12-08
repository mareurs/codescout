---
kind: entry
status: open
title: docs/templates/session-log.md and the reconnaissance skill still teach the copied session-log file
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md
status_since: 2026-11-21
---

**Open.** The spec (decision D7) says the old template systems leave: `docs/templates/session-log.md` and the archetypes of `tracker_design.rs`. Build step 2 added the replacement, `codescout box new worklog`, but removed nothing. The `reconnaissance` skill of the codescout-companion plugin still tells an agent to copy `docs/templates/session-log.md` into a new `<topic>-session-log.md`.

**Update 2026-12-08.** The reconnaissance skill (`claude-plugins/codescout-companion/skills/`) no longer names `docs/templates/session-log.md` (grep over the skills directory: no hit). The template file still exists, so the rest of this entry stands. **Coordination.** Plan C of the frictions work (session `764cde1f`) changes the same skill. Edit the skill once, not twice.

**What would close it.** Build step 4 (the 17 live work logs migrated) done, then the skill text points at `codescout box new worklog`, and the template file and the archetypes are removed in one commit with their citations.
