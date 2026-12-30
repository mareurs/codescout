---
kind: entry
status: inbox
title: box add with a title and no body commits the bare template placeholders and does not say so
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:cfebe4bd-4f2c-4e94-b0b9-7eb66970148f'
session: cfebe4bd-4f2c-4e94-b0b9-7eb66970148f
severity: low
status_since: 2026-12-30
tool: box
---

The entry's body is then `**What:** <one line>` and so on. Filling the skeleton is on purpose; the silence is the problem: the answer does not mention it, the exit code is 0 and `check` reports no finding.

**Seen 2026-12-30:** in a throwaway repository, `codescout box add --kind note --title "..."` was committed with the placeholder lines, and `check` printed "no findings".

**Suggested fix:** one note in the answer that the body is still the empty template, and a `check` finding for an open entry whose body equals the template.

## Now

**Fixed on `experiments` (branch `box-add-template-note-and-commit-subdir`, commits `ab56590c7`, `12c9edc87`), awaiting live install verification:** `codescout box [<key>] add` with no body now emits a `note:` (`notes` in `--json`) when filling from `## Entry template`, and `codescout box [<key>] check` reports an `unfilled_template` finding (exit 1) for any live open entry whose body still equals the bare template (even when `## Relations` is present). Verified 0 unfilled entries across all 50 collections of this repository.
