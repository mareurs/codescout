---
kind: entry
status: inbox
title: box edit and reaffirm refuse an unknown flag without the flags they do take, and edit has no --topics although add has
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:64964290-1ac0-4bc5-b0fb-db70f1f9c716'
session: 64964290-1ac0-4bc5-b0fb-db70f1f9c716
severity: low
status_since: 2026-12-30
tool: box
---

**Seen:** in 7 days one project's usage log holds 17 of these refusals ("`X` is not a flag of `Y`; a flag that follows is not guessed at"). The flags: `--note` on `reaffirm` (3), `--insert` (3), `--anchor` (2), `--topics` (2) and another declared field (2) on `edit`, and others once each.
**Cost:** one more turn each time, for `--help`, because the refusal names no flag that would work.
**Wanted:** the refusal prints the flags of that verb, or the one that does the job: for a declared field, the JSON `{"fields": …}`; for `reaffirm --note`, `--text reason -`.
**Replay:** `codescout box <collection> edit <entry> --topics x`.
