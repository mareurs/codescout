---
kind: entry
status: open
title: box new refused for a checkout without the derived-index opt-in still leaves .codescout/write.lock and write.lock.holder
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
severity: low
status_since: 2026-12-06
---

**Symptom (reproduced 2026-12-06, installed binary at 7e1c0a3f0+):** in a fresh git repository with one empty commit and no `.gitignore`, `codescout box new --project <repo> <template dir> probe/recon --title Probe` prints `NOT DONE — this checkout has not opted in to the derived index, ...` and exits 2. Afterwards `.codescout/` exists and holds two empty files, `write.lock` and `write.lock.holder`; `git status` shows both untracked. `codescout box help` says "Exit 2: refused, nothing written". Reported by session overseer-bb, which met it while probing `box new` in a scratch repository.

**Repro:** `R=$(mktemp -d /dev/shm/x.XXXX); git -C $R init -q; git -C $R -c user.email=t@t -c user.name=t commit -q --allow-empty -m init; codescout box new --project $R <codescout-companion>/skills/reconnaissance/recon-box probe/recon --title Probe; git -C $R status --short --untracked-files=all`

**Cause:** not traced. The refusal text comes from `not_opted_in_refusal` (`src/librarian/tools/mod.rs:836`); the file names from `LockFile::Write` (`src/agent/write_guard.rs:229`). The files exist after the refusal, so the lock is created on a path that runs before the opt-in check or ignores its result.

**Related:** [[2026-11-21-a-make-in-a-fresh-repository-leaves-codescout-write-lock-and]] (done) covered a SUCCESSFUL make, fixed by the activation writing the ignore lines. Here the call is refused before any activation wrote them, so the files land untracked.

**Fix direction:** check the opt-in before taking the write lock, or remove a lock file that this call created when it refuses, so that exit 2 writes nothing.
