---
kind: entry
status: live
title: Do the committed augmentation sidecars of this repository restore after a reindex?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- librarian
---

**Measures:** Whether this repo's **committed** augmentation sidecars actually restore. Copies every artifact declaring `expects_augmentation: <path>.yaml` plus its sidecar into a throwaway git repo, points a codescout server at a catalog that has never held them, runs one `reindex`, and reports the restored count, each artifact's `entry_collection`, and whether `params` stayed empty

**Run:** `codescout py <attached probe_augmentation_restore.py> [--repo P] [--binary P] [--keep] [--json]`; exits **1** if fewer restored than declared, if any `params` travelled, or if two prompts match

**Know before you run it:** **A corpus with no `.git` reports `restored: 0, errors: 0`** — character-identical to "nothing needed restoring", because `restore_declared_augmentations` resolves the sidecar against `lookup_git_root` and `continue`s silently when there is none. The probe runs `git init` for exactly that reason; keep it if you adapt this, or the run is a false negative. The **count cannot see a collision** — N artifacts all restoring ONE sidecar still counts N — so the discriminator is distinct **prompts**; `entry_collection` repeats are legitimate (two trackers may both name their array `tasks`) and are printed for information only. Measures the working tree, not HEAD. Proves restore-when-absent only; never-overwrite is covered in-process by `reindex_never_overwrites_a_live_augmentation`. Baseline 2026-08-30: **9/9 restored, 9 distinct prompts, `params={}` throughout**
