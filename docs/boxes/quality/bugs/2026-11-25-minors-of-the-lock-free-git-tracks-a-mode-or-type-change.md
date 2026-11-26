---
kind: entry
status: open
title: 'minors of the lock-free git_tracks: a mode or type change reads unchanged, two false changed cases, the fail-safe has no test'
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

Found by the review of 103cba411 (no Critical or Important finding). Items 1-3 of the parent bug are closed as claimed.

- **A mode or type change reads unchanged (files.rs:358-366).** The check compares blob ids only; the old `git diff HEAD` also caught (A11) a committed 100644 file chmod'ed +x with the same bytes, and (A12) HEAD holding a symlink while the working copy is a regular file holding the link target. Both need an edit outside attach. Fix: `git ls-tree -z HEAD -- ./<rel>` and compare mode as well as id, or document modes as out of scope.
- **Two false "not unchanged" cases (files.rs:359).** (A4) autocrlf=true or `text=auto` with a CRLF blob already in HEAD: `hash-object` does not load the index, so it skips git's safe-crlf rule. (A6) `.gitattributes` deleted from the working copy but present in the index. The cost is one extra git line; the old code was right in both. Accept or note in the docstring.
- **Docstring says "read-only" (files.rs:331).** Under git-lfs or a clean filter with side effects, `hash-object --path` writes `.git/lfs/{tmp,objects}`. It takes no index lock. Suggested wording: "takes no index lock".
- **The fail-safe has no test.** A cheap trigger: `filter.x.clean=false` with `*.txt filter=x` makes `hash-object` fail and the function must return false. The second assertion of the EOL test (files.rs:2030-2031) proves nothing. `--path=<rel>` is redundant with the file argument (harmless).
