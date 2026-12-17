---
kind: entry
status: promoted
title: box repoint rewrites a history sentence and a pointer to a moved ledger's entry into false statements
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25, `windows-platform-support` moved to `docs/research/2026-11-25-windows-platform-support-notes.md` and its 37 issues to the box `windows`):** the dry run of `codescout box repoint` listed about 35 documents with 60 citations of the old path or the old key. The apply on five live documents turned `**Tracker:** WIN-38 in docs/trackers/windows-platform-support.md` into `WIN-38 in docs/research/…-notes.md` (WIN-38 is an entry of the box, not a section of the notes), and turned `diffing windows-platform-support.md's body table against params … found 7 rows` into the same sentence about the notes file, which never had that table or those params.

**Facts read:** the help says "Archived documents are not read", but the dry run listed 25 files under `docs/issues/archive/`. `skip` matches a path suffix, so a directory cannot be skipped: I built a list of 30 paths from the dry run output.

**What I did:** reverted the five documents (`git checkout --`, they held only the verb's change) and edited the two live pointers by hand (`4750a3e02`). The history sentences stay as written.

**Worth keeping:** a moved ledger that splits in two (entries to a box, prose to a notes file) has no single new path, so a blind repoint cannot be right. Read each citing sentence, as the entry "a search for a tracker path also finds another repository's tracker" already says, and repoint only the sentences that point at an entry.

## Closed

**Promoted to:** [[2026-12-17-box-repoint-rewrites-a-history-sentence-and-a-pointer-to-a]]
