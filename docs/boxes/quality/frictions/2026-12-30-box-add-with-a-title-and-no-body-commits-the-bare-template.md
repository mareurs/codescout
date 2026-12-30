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
