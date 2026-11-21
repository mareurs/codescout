---
kind: entry
status: open
title: A make in a fresh repository leaves .codescout/write.lock and write.lock.holder untracked
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/plans/2026-11-21-box-templates-and-new.md
status_since: 2026-11-21
---

**Open.** The live write run of `codescout box new worklog trial --title "Trial"` in a fresh `git init` repository left `.codescout/write.lock` and `.codescout/write.lock.holder` untracked. The make writes through the `doc` door, and the door takes the write lock. This repository's `.gitignore` names the locks, so the noise is invisible here; a fresh repository has no such line, and `git status` shows two files that nobody should commit. The `commit it:` block of `new` lists only the readme (and a changed `key-space.toml`), so a caller who runs `git add -A` would commit the locks.

**Came from.** The live run of Task 5 (plan `2026-11-21-box-templates-and-new.md`, `## Outcome`, "Live run, writes").

**What would close it.** A decision on who owns the ignore line (the door when it creates `.codescout/`, or the repository). If the answer is that a lock file in `git status` is a defect, file a bug in `docs/issues/` and link it here.
