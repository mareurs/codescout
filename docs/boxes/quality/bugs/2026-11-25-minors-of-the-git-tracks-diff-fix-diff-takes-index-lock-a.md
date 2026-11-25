---
kind: entry
status: fixed
title: 'minors of the git_tracks diff fix: diff takes index.lock, a failed diff reads unchanged, a staged other version is invisible'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

Found by the scoped re-review of 2ffc7e4a1 (no Critical or Important finding).

- **index.lock (files.rs:348).** Porcelain `git diff --quiet HEAD` refreshes a stale stat cache and writes `.git/index` through `index.lock` (strace-confirmed; `GIT_OPTIONAL_LOCKS=0` did not stop it). The lock is non-blocking, so it never corrupts the index, but for a short window a peer's `git add` or `git commit` can fail with "index.lock: File exists". New: `check_destinations`, the read-only pre-check, now reaches `git_tracks`, so it can write the index. Lock-free options: `git diff-index --quiet HEAD -- <rel>` (exit 1 on stale stat, the harmless direction), or compare `git rev-parse HEAD:./<rel>` with `git hash-object --path=<rel> -- <rel>`.
- **A failed diff reads unchanged (files.rs:351).** After `cat-file` succeeds, a diff that fails to start or exits 128 returns true; `map_or(false, |o| o.status.code() == Some(0))` would fail safe (a false "not unchanged" costs a git line, a false "unchanged" hides a change). Not reachable on any path the reviewer could build.
- **A staged other version is invisible (files.rs:343-351).** HEAD holds A, the index holds B, the working copy is A again: `git diff HEAD` exits 0, the file is labelled `(committed) (unchanged)`, and a peer's plain `git commit` records B. Contrived. `git diff-index --quiet --cached HEAD -- <rel>` closes it (read-only, no lock). The docstring "the index does not count" hides it.

## Fix provenance

- **SHA:** `103cba41142ee6456b5932bd1324f5025a9be8a6` (`experiments`)
- **patch-id:** `798ef8300588b79bff4f4110664536b666dd1b54`
