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

## F-13 — A measurement fixture without a category cannot show that category's effect: GIT_COMMON_DIR measured as no change on committed files only

**Valid:** dated 2026-11-21

**Observed:** On 2026-11-20 the bug file for `lifecycle::scan` recorded `GIT_COMMON_DIR` as "no change" for `git ls-files --cached --others --exclude-standard`. The fixture held only committed files. `GIT_COMMON_DIR` moves where git reads `info/exclude` and `core.excludesFile`, and an exclude file applies only to untracked files (`--others`). With a second repository whose `info/exclude` holds `*.md`, the untracked Markdown files vanish and the tracked ones stay. The brief carried the "no change" result as a prohibition: it forbade the implementer to remove `GIT_COMMON_DIR`.

**Caught by:** the Opus review of the first fix commit, which measured with an untracked file, and a repeat of the measurement by the controller. Not caught by the implementer, who followed the brief, and not by the gate.

**Cost:** one fix round, and a brief that said the wrong thing for one round. Had the review not measured, the merged list would have omitted a name that hides a new, uncommitted document from the key check.

**Why it happens:** the proposition "this variable changes nothing" needs a fixture that holds every kind of input the command distinguishes: tracked and untracked here. A fixture without one kind returns the same output with and without the variable, so its result says nothing about that kind.

**Rule for the next measurement:** before writing "no change" about a variable, name the inputs the command treats differently (tracked, untracked, ignored, in a subfolder, upper-case extension) and put one of each in the fixture. A "no change" result carries the list of kinds it covered.

**Related:** the git spawn audit of the same day found two more production calls with the same exposure; the second measurement used the fuller fixture and found real effects (`docs/issues/archive/2026-11-21-two-production-git-calls-answer-wrongly-and-silently-when-a-git-variable-is-exported.md`).

**Index row:** | F-13 | 2026-11-21 | med | process-gap | open | **A measurement fixture without a category cannot show that category's effect** — `GIT_COMMON_DIR` read as "no change" on a fixture of committed files only; its effect is on untracked files; the brief turned the result into a prohibition and the review found it |

**Promoted from:** [[2026-11-21-a-measurement-fixture-without-a-category-cannot-show-that]]
