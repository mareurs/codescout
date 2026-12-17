---
kind: entry
status: done
title: 'Name a ledger from the TAXONOMY row, never from its prefix: RC-N is review-catches'
closed: 2026-12-17
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (2026-11-26):** the E7b-2 hand-back listed the ledgers that the params refusal blocks. I wrote "reconnaissance-patterns (RC)" in the STATE memory and in a residuals entry. `docs/TAXONOMY.md` says RC-N is `docs/trackers/review-catches.md`; `reconnaissance-patterns` is the prose ledger R-N and holds no params. Two records were wrong for an hour and a plan nearly named the wrong file.

**Cause:** the name came from a sidecar list in a subagent report, joined to a prefix from memory. Neither was checked against the row that defines the prefix.

**Rule:** a prefix, a file and an artifact id are one fact. Take all three from the TAXONOMY row and the catalog row, in one look, before you write them anywhere. Repaired in commit `a02c71c6c`.

## Closed

Swept 2026-12-17. One-off repair done in a02c71c6c; docs/TAXONOMY.md lines 122 and 130 are correct.
