---
kind: entry
status: in-force
title: Cherry-Pick SHA Discipline
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

Record the fix SHA and its patch-id, once, at fix time.
- A SHA is positional. After `git rebase master`, the experiments-side originals of cherry-picked commits become orphans and `git branch --contains` returns empty. Measured 2026-08-19: 10 of 63 archived bug files had lost their fix pointer, with the objects absent from the object DB (the reflog cannot help).
- `git show <sha> | git patch-id --stable` is a content hash of the diff and survives rebase and cherry-pick. Zero genuine collisions across 3594 commits; all 104 duplicate patch-ids were the same change on two branches.
- To recover an orphaned commit, resolve its patch-id with redirects into a scratch directory outside the repo (avoid RAM-backed `/tmp`). A pipe from unbounded `git log -p` is refused by Iron Law 3 when the capture cannot be kept (always in the background), and a capture keeps at most 4 MiB:

```
git log --all -p > <scratch>/all.patch
git patch-id --stable < <scratch>/all.patch > <scratch>/patch-ids.txt
grep <first-12-of-patch-id> <scratch>/patch-ids.txt
```
- `git log master --oneline --grep="<subject>"` is a weaker fallback: subject probes returned 2 to 153 candidates.
