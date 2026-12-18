---
kind: entry
status: fixed-verified
title: The moved-path pre-commit warning counts [[key]] citations and readme.md basenames, so a clean box mv commit prints 55 KB of false citers
closed: 2026-12-18
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-18
tool: pre-commit moved-path check
---

**What happened (2026-12-13, session 38ed83f7):** the commit 4bcdbc63f of `codescout box mv knowledge/debug system/debug --apply` printed "note: this commit MOVES a path that files it is not committing still cite", with a stderr of about 55 KB. `box mv` had rewritten every path citation, and `git grep 'boxes/knowledge/debug'` found 0 left. The citers it listed cite by entry key, e.g. `[[2026-11-22-build-at-a-constant-path-in-a-private-mount-namespace]]` in `docs/boxes/knowledge/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md`, which a move does not change, or match only the basename `readme.md` (`src/prompts/guides/tracker-conventions.md`, `tests/librarian/fixtures/repo_a/README.md`).

**Cost:** one check by hand to tell the warning was false, and 55 KB of output in the context.

**Fixed 2026-12-17:** branch `fix/friction-wave-5`, commit 13c84fc25, merged into experiments at 378b707c8. The scan matches `<key>.md` for a box entry and `<folder>/readme.md` for a readme (any other file keeps the bare stem), and it lists the first 20 citers and counts the rest. Tests: three cases in tests/hooks-discrimination.sh section 12. Not yet re-measured with scripts/friction-probe.py.

**Wanted:** the check skips a `[[key]]` citation of a box entry whose key did not change, and does not match on a basename such as `readme.md`; or it says how many citers are path citations.

## Now

Triage 2026-12-18: fixed in HEAD by 13c84fc25 (scripts/pre-commit-orphaned-citations.sh:84-91 matches <key>.md and <folder>/readme.md; LIMIT=20). Waits on a friction-probe re-measurement for fixed-verified.

## Closed

Replayed 2026-12-18 on the current tree: `bash tests/hooks-discrimination.sh` ran the real pre-commit hook against throwaway git repositories and ended `passed=468 failed=0`. Its section 12 holds the cases of fix 13c84fc25 (an ancestor of HEAD): a moved entry cited by its key is not a citer, a bare `readme.md` mention is not a citer of a moved readme, and a list of more than 20 prints `and 5 more`. This is a replay of the fix's own regression suite, not an organic sighting.
