---
kind: entry
status: done
title: 'handover-d1-d5: the draft''s date, version and audit id were wrong, taken or already filed'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the handover `changelog-reader/docs/reports/2026-12-14/handover/codescout.md` held five drafts marked "unrun". Checked against their sources: D5 dated commit `b9e75dd` 2026-07-23, and git says 2026-07-05. D5's title said "Superpowers 7.1.0", but `plugin.json` at that commit says 6.1.1 and 7.1.0 was released on 2026-12-12. D3 and D4 took the ids A-58 and A-59, which existed. Another session had filed and measured D3 as A-64 while I read the handover.

**What I did:** checked each date, version and id with git, `gh api` and `codescout box find` immediately before filing. I did not file D3, filed D4 as A-65, and filed D1, D2 and D5 with the corrections stated in their text.

**Worth keeping:** a handover draft is a plan, not a record. Before filing from it, check each date, version and id against the source, and check `codescout box find` for the entry, because a peer may have filed it since.

## Closed

A general habit that names nothing of this repository. Instance behind [[2026-12-14-handover-check-each-date-version-and-id-of-a-draft-against]].
