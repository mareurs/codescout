---
kind: entry
status: inbox
title: The moved-path pre-commit warning counts [[key]] citations and readme.md basenames, so a clean box mv commit prints 55 KB of false citers
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-13
tool: pre-commit moved-path check
---

**What happened (2026-12-13, session 38ed83f7):** the commit 4bcdbc63f of `codescout box mv knowledge/debug system/debug --apply` printed "note: this commit MOVES a path that files it is not committing still cite", with a stderr of about 55 KB. `box mv` had rewritten every path citation, and `git grep 'boxes/knowledge/debug'` found 0 left. The citers it listed cite by entry key, e.g. `[[2026-11-22-build-at-a-constant-path-in-a-private-mount-namespace]]` in `docs/boxes/knowledge/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md`, which a move does not change, or match only the basename `readme.md` (`src/prompts/guides/tracker-conventions.md`, `tests/librarian/fixtures/repo_a/README.md`).

**Cost:** one check by hand to tell the warning was false, and 55 KB of output in the context.

**Wanted:** the check skips a `[[key]]` citation of a box entry whose key did not change, and does not match on a basename such as `readme.md`; or it says how many citers are path citations.
