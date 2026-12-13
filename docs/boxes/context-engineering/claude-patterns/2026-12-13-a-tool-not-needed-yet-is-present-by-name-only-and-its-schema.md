---
kind: entry
status: open
title: A tool not needed yet is present by name only, and its schema loads on request
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/ToolSearch, deferred tools; Skill
status_since: 2026-12-13
surface: system-reminder
---

**Valid:** dated 2026-12-13

**Quote:** "The following deferred tools are now available via ToolSearch. Their schemas are NOT loaded". Later in the same session a reminder said: "ToolSearch is no longer available. Tools listed earlier as deferred that are still available are declared in full: call them directly."

**Pattern:** lazy schemas. The name is enough for the model to know a tool exists; the cost is paid on first use. A change of this state mid-session arrives as a system reminder.

**codescout:** has. codescout picks its own up-front tools: [[2026-12-05-codescout-costs-about-4-9k-tokens-per-claude-code-request]].
