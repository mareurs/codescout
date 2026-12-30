---
kind: entry
status: fixing
title: 'The session-start hot view prints "open since <date>" for an entry in any open status: a labeling entry with status marked read as work that still waits'
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:2d43e75a-5070-4d55-8c8a-b57c1efe586a'
- '2026-12-30 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 2d43e75a-5070-4d55-8c8a-b57c1efe586a
severity: low
status_since: 2026-12-30
tool: hot-view
---

The hot list writes the fixed words "open since" (src/librarian/lifecycle/hot_view.rs, line 336 at HEAD on 2026-12-30), while the other branch (line 358) prints the entry's own status. An entry with status `marked` (all marks given, not scored yet) showed as "open since 2026-12-23". A session told its user several times over two days that they still had to mark that sheet. The user had done it a week before.

Fix: print the status name there too when it is not the collection's first status, for example "marked since 2026-12-23".
