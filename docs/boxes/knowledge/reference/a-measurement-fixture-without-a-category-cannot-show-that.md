---
kind: entry
status: in-force
title: 'A measurement fixture without a category cannot show that category''s effect: GIT_COMMON_DIR measured as no change on committed files only'
anchors:
- docs/conventions/testing-discipline.md sha256:ab27fddeb4f6e2507b41f90dddd14a2dd11952372ffc73a7e04b1a0a09aeaf6b
created: 2026-12-24
entry_kind: reference
log:
- '2026-12-24 new created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 new -> in-force codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-24
status_since: 2026-12-24
---

Before recording that an input or environment variable has "no effect" on a command (`docs/conventions/testing-discipline.md`), enumerate every input category the command treats differently (e.g., tracked, untracked, ignored, nested subfolder, upper-case extension) and include at least one of each in the fixture. Every "no change" measurement must list the categories its fixture covered.

- **Measured incident (2026-11-20..21):** A `lifecycle::scan` measurement recorded `GIT_COMMON_DIR` as "no change" for `git ls-files --cached --others --exclude-standard` on a fixture containing only committed files, and the implementer brief turned that reading into a prohibition against clearing `GIT_COMMON_DIR`.
- **Why the fixture was blind:** `GIT_COMMON_DIR` shifts where git reads `info/exclude` and `core.excludesFile`, which filter only untracked files (`--others`). When re-measured with an untracked `.md` file and a second repo's `info/exclude` holding `*.md`, untracked Markdown files vanished while tracked ones stayed.
- **Corroboration:** Re-running the same-day git spawn audit with the full category fixture uncovered two additional production git calls with silent wrong answers under exported `GIT_*` variables (`docs/issues/archive/2026-11-21-two-production-git-calls-answer-wrongly-and-silently-when-a-git-variable-is-exported.md`).

**Promoted from:** [[2026-11-21-a-measurement-fixture-without-a-category-cannot-show-that]]
