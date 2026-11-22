---
kind: entry
status: open
title: About 54 documents still cite the 60 legacy bug paths that moved into the bugs box
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
status_since: 2026-11-22
---

Commit 69fea5e42 (and the pilot commit 95e9f91e8) moved 59 bug files from `docs/issues/` into `docs/trackers/ledgers/bugs/`. The commit hook counted 60 citations in 54 files of the old paths: plans, specs, trackers, three memories, archived bugs and six archived issues.

Each moved entry has a new id and a new key, so a citation of the old path or the old id resolves to nothing.

**Resume:** list the citations again with `git show --name-status -M 69fea5e42` against `grep -rn <old stem>`, then repoint each live one to the new entry key. An archived document may keep its old citation. Two files named in the hook output cite a moved bug from inside the bugs box itself.

**Not moved:** two legacy files were never tracked by git, so they stayed in `docs/issues/`: `2026-11-22-nested-read-only-memory-mount-leaves-member-configuration.md` and `2026-11-22-deleted-rust-worktree-retains-5-2-gib-swapped-lsp-state.md`. Their entries exist in the box, so each bug now has two copies until the untracked file is removed.
