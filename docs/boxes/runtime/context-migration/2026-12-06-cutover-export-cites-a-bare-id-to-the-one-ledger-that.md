---
kind: entry
status: done
title: cutover export cites a bare id to the one ledger that defines it, and in repositories that reuse a prefix most of those citations are wrong
closed: 2026-12-06
created: 2026-12-06
entry_kind: lesson
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-06 open -> done codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

**What happened:** The O2 run (2026-12-05) exported 15 repositories. The export rewrote 2,645 bare ids such as `W-2` into `[[ledger:W-2]]`, always to the one ledger of the repository that defines the id as an entry. Read by hand on 2026-12-06: eduplanner-ui 71 of 87 wrong (`eduplanner-ui:535d5149`), backend-kotlin 198 of 1,537 wrong (`backend-kotlin:e39f54667`), claude-plugins 2 of 11 (`claude-plugins:1256b74e`). A sample of MRV-poc, ie-pal-engine and the small repositories found them right.

**The three wrong shapes:** (1) a document's own id written as a table row, bold paragraph or list item rather than an entry heading, so the export did not see the definition: archived session logs whose `W-n` rows came to cite the one live session log; a spec whose own `ADR-2` came to cite another spec. (2) A label of another scheme that shares the prefix: review findings `M-n`, test or soft-term names, harness scenario ids. (3) An id of another repository or a fixture, and ids inside a quotation.

**Lesson:** Before committing an export, group its `rewritten: bare token` rows by prefix and ledger, and read each group where the prefix is common (W, F, T, R, Q, H, ADR) or the repository holds several logs with one scheme. Restore a wrong one to the bare id, not to a guessed ledger, and check that each restored line equals its pre-export text byte for byte. Write an id of another scope as inline code. Triage: a citing file that named the ledger before the export is usually right; one with no signal is where the errors are. Bug: `2026-12-05-cutover-export-rewrites-a-bare-token-to-the-repository-s` in quality/bugs.

## Closed

The wrong rewrites are repaired (`eduplanner-ui:535d5149`, `backend-kotlin:e39f54667`, `claude-plugins:1256b74e`), and `cutover export` is deleted on branch e8-6 (`d61a68179`).
