---
kind: entry
status: open
title: 'The final output has a contract: what to say after the call, and what not to repeat'
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: audience
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/pages guide; Claude Code/ReportFindings
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** Pages guide: "After a publish, say in one sentence what the page is … and give the user the url." `ReportFindings`: "call it once with the verified findings … and do not also print the findings as text."

**Pattern:** the tool fixes the shape of the turn that follows it, so the result reaches the user once and short.

**codescout:** partial. Only the onboarding prompt (the `onboarding_prompt` surface of `src/prompts/source.md`) fixes the closing turn: `src/prompts/source.md#@response-embedding-choice` ("tell the user in one sentence which embedding model was set up") and `#@finish-report` ("Tell the user in three lines or fewer what you wrote and what you could not verify"). A grep of `src/tools/**/*.rs` found no tool that does. `src/prompts/README.md` rule 11 warns that a request in tool output is "read and not acted on", which this pattern would have to beat.
