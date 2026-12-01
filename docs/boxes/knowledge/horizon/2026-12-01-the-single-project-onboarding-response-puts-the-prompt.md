---
kind: entry
status: open
title: The single-project onboarding response puts the prompt inside a pretty-printed JSON string, so every newline is escaped
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
source: onboarding generated-map branch, task 6 review
status_since: 2026-12-01
when: later
---

**What exists today:** `Onboarding::call_content` in `src/tools/onboarding.rs` (about line 410) answers a single-project run with `serde_json::to_string_pretty` of `{"summary": ..., "instructions": <prompt>, ...}`. The prompt is a multi-line Markdown text, so every newline and quote inside it reaches the agent as an escape (`\n`, `\"`) in one long JSON string.

**What is missing:** a response that reads as the prompt. Not measured: whether the escapes change what an agent does; the cost in tokens is the escapes only.

**Idea:** a Markdown block for the prompt, then a small JSON block for the remaining fields (`summary` and the carried fields), as `perform_full_onboarding` builds them. This is the "natural for an agent" and "token economy" laws of the IRON LAW; it costs a second shape for the response, so it replaces the JSON string and does not add a mode.

**Scope note:** the change is to a tool response, outside the box system; it sits here until a better home for tool-response proposals exists (`docs/trackers/capability-proposals.md` is the named one).

**Done when:** a test pins the response shape, and one run of a fresh agent through onboarding follows the prompt as before.
