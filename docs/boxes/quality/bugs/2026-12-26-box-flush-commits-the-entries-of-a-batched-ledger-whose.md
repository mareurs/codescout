---
kind: entry
status: open
title: box flush commits the entries of a batched ledger whose readme is untracked, so HEAD holds entries without their collection
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: low
status_since: 2026-12-26
---

**Summary:** in a collection with `commit: batched` whose `readme.md` is not in git, `codescout box flush` commits the entry and not the readme. History then holds entries of a collection that nothing defines, the state that [[2026-11-27-commit-new-entries-commits-an-entry-while-its-collection]] (fix `5ae388cfc`) removed for `new-entries`.

**Measured (2026-12-26, binary of `feat/promote-ruling` at `cc8649b69`, throwaway repository, caller with a session id):** a friction promoted by the root view, then `box flush`: the commit held the entry only; HEAD had no `readme.md` of that collection.

**Fix (proposal):** `flush` uses the same check (`uncommitted_readmes`, `src/cli/boxes/commit.rs`) and refuses with the same line.

**Test to add:** batched ledger with an untracked readme, one new entry, `flush`: refused and the readme named.
