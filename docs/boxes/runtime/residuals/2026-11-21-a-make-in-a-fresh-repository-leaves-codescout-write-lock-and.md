---
kind: entry
status: done
title: A make in a fresh repository leaves .codescout/write.lock and write.lock.holder untracked
closed: 2026-11-22
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/plans/2026-11-21-box-templates-and-new.md
status_since: 2026-11-22
---

**Done by decision A (operator, 2026-11-22):** the activation owns the ignore lines. `IGNORED_AT_ACTIVATION` (`src/memory/mod.rs`) names `.codescout/write.lock` and `.codescout/write.lock.holder` since `67f1e6f3a` (patch-id `ad4692f74673119291a7c5bdacbd6cfaa3e98c41`; local, not pushed; gate green: FMT, CLIPPY, LEAN and DEFAULT exit 0, Python 2282 passed). **Limit that stays:** the CLI door alone, in a repository no server ever activated, still leaves them untracked, because `open_ctx` builds no `Agent`. `.git/info/exclude` (option C) would cover that case and is not chosen. **That limit is gone since 2026-12-30** (`8b2e4dabb`, patch-id `07c7ee9bfdb4b87be20bc7b1415963f8d770b9d9`): a CLI write puts the same lines in `info/exclude`. The live write run of `codescout box new worklog trial --title "Trial"` in a fresh `git init` repository left `.codescout/write.lock` and `.codescout/write.lock.holder` untracked. The make writes through the `doc` door, and the door takes the write lock. This repository's `.gitignore` names the locks, so the noise is invisible here; a fresh repository has no such line, and `git status` shows two files that nobody should commit. The `commit it:` block of `new` lists only the readme (and a changed `key-space.toml`), so a caller who runs `git add -A` would commit the locks.

**Came from.** The live run of Task 5 (plan `2026-11-21-box-templates-and-new.md`, `## Outcome`, "Live run, writes").

**What would close it.** A decision on who owns the ignore line (the door when it creates `.codescout/`, or the repository). If the answer is that a lock file in `git status` is a defect, file a bug in `docs/issues/` and link it here.
