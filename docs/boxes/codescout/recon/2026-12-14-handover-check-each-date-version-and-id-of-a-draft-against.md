---
kind: entry
status: done
title: 'handover: check each date, version and id of a draft against its source, and the box, before you file it'
closed: 2026-12-24
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** a handover draft marked "unrun" is a plan. Before filing it, check each date with git, each version with the source file or `gh api`, each audit or entry id with `ls` of the box, and run `codescout box find` for the entry, since a peer may have filed it.

**Applies when:** you file box entries from a draft that another session or another repository wrote.

**Because:** [[2026-12-14-handover-d1-d5-the-draft-s-date-version-and-audit-id-were]]

## Closed

A general habit that names nothing of this repository. Verify dates, versions and ids of another session draft before filing; rarely recurs, names only box find.
