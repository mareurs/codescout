---
kind: entry
status: done
title: 'typed-area-find: the recon skill names a verb  that this repository''s recon box lacks'
closed: 2026-12-03
created: 2026-12-01
entry_kind: friction
log:
- '2026-12-01 open created codescout:anonymous'
- '2026-12-03 open -> done codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
status_since: 2026-12-03
---

**What happened:** The skill's Phase 1 says to run `codescout box recon lessons`. In this repository the call printed `NOT DONE — box codescout/recon has no verb "lessons"; its verbs: none`. The box lives at `codescout/recon`, and the address `recon` resolves to it.

**What I did:** Skipped the lessons read and scouted the code directly (src/cli/boxes/read.rs, promote.rs, write/rewrite.rs).

**Worth keeping:** Either the skill's box template ships a `lessons` verb that this box never received, or the skill text is ahead of the box. Check `codescout box recon help` before the next scout.

## Closed

recon box now has the lesson kind, the lessons verb and the check verb (readme and scripts from the skill template)
