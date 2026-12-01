---
kind: entry
status: open
title: 'typed-area-find: the recon skill names a verb  that this repository''s recon box lacks'
created: 2026-12-01
entry_kind: friction
log:
- '2026-12-01 open created codescout:anonymous'
status_since: 2026-12-01
---

**What happened:** The skill's Phase 1 says to run `codescout box recon lessons`. In this repository the call printed `NOT DONE — box runtime/recon has no verb "lessons"; its verbs: none`. The box lives at `runtime/recon`, and the address `recon` resolves to it.

**What I did:** Skipped the lessons read and scouted the code directly (src/cli/boxes/read.rs, promote.rs, write/rewrite.rs).

**Worth keeping:** Either the skill's box template ships a `lessons` verb that this box never received, or the skill text is ahead of the box. Check `codescout box recon help` before the next scout.
