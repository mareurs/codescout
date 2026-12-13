---
kind: entry
status: open
title: A limit of the environment comes with its substitute, and the agent is told not to fake what cannot work
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/pages guide
status_since: 2026-12-13
surface: guide
---

**Valid:** dated 2026-12-13

**Quote:** "Refused or ignored: alert, confirm and prompt; window.print; downloads … Build dialogs into the page, offer a Copy button where you would offer an export". "If none does, tell the user what cannot work, and do not fake it."

**Pattern:** each refusal of the sandbox is paired with what to build in its place, and a fake success is named as the failure to avoid.

**codescout:** has. Each Iron Law pairs the banned call with its substitute: "NEVER full-read source → symbols(path) overview" (`src/prompts/source.md#@iron-law-full-read`). The "do not fake it" half is the ADR [[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays]].
