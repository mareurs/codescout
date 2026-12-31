---
kind: entry
status: inbox
title: codescout box <box>/<collection>/<entry> is refused as an unknown collection, although codescout prints entries in that form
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

**Seen:** `codescout box <box>/<collection>/<entry-key>` answers "no collection "…" has a readme under docs/boxes/<box>/". `reaffirm` and other verbs print candidate links in exactly this three-part form, so an agent copies it.
**Cost:** one more turn. It is 2 of the 30 refusals of this family in 7 days of one project's usage log; the others are plain wrong names.
**Wanted:** read the three-part address as `show`, as an entry key in the verb slot already is, or say `codescout box <box>/<collection> show <entry-key>` in the refusal.
**Replay:** take any entry address that `reaffirm` prints under `candidate_links` and pass it to `codescout box`.
