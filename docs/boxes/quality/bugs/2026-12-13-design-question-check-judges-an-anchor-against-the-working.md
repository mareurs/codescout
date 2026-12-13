---
kind: entry
status: open
title: 'Design question: check judges an anchor against the working tree, while add and reaffirm accept only a file equal to HEAD'
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:4db54285-1511-4bec-ba47-85be9346cb31'
severity: low
status_since: 2026-12-13
anchors:
- src/librarian/lifecycle/timeline/load.rs sha256:7d88fff39f53f2bf710d4e936a88c00fe7d51191215b74ac43278677c8d364ea
---

**Seen:** 2026-12-13, overseer repository, codescout built from 95e5c2de9. Two `surface` entries of `context-engineering/architecture` are anchored at `src/sleep/mine.ts`. The last commit on that file (5ab3c1f, 07:33) is older than the entries' last `reaffirm` (overseer 7f72370, 07:42). A peer session then changed `mine.ts` without committing (+81 lines). `codescout box context-engineering/architecture check` flags both entries "suspect: anchor src/sleep/mine.ts changed", and `reaffirm --anchor src/sleep/mine.ts#...` refuses with "the file differs from HEAD (staged or unstaged changes); commit it first". The entries stay suspect, and no one but the peer can clear them.

**The two sides:**
- Write: `prepare` anchors a target only when the file is "equal to `HEAD` in the working tree and in the index" (`src/librarian/lifecycle/anchor/prepare.rs:89-92`).
- Read: the timeline loader reads the file from disk, `self.loader.door.text(&self.root.join(path))` (`src/librarian/lifecycle/timeline/load.rs:521-523`), so `check` hashes the working tree.

**Why it matters:** in a checkout shared by several sessions, a peer's unfinished work turns entries suspect, and the reader cannot tell a committed change from work in progress. The suspect flag then asks for a re-read that cannot end in `reaffirm`.

**Question (not decided):** which is intended?
- (a) `check` judges against HEAD, the same text a hash may be written for: stable, late by one commit.
- (b) `check` keeps the working tree but names the case apart, e.g. "anchor X changed in the working tree only (uncommitted)", so a reader knows to wait for the commit.
- (c) As now, by design: then say it in the refusal of `reaffirm` or in the check line.
