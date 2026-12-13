---
kind: entry
status: dropped
title: 'A field written for a person has its own rules: short, plain, and not a copy of the payload'
closed: 2026-12-13
codescout: missing
created: 2026-12-13
entry_kind: pattern
layer: audience
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> dropped codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
retrieved: 2026-12-13
source: Claude Code/Bash, ReportFindings, PushNotification
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `Bash` `description`: "Say what the command does in plain words: do not echo the command's text". `ReportFindings` `short_summary`: "(≤60 chars): the claim alone". `PushNotification`: "Keep the message under 200 characters … Lead with what they'd act on".

**Pattern:** two audiences in one call: the payload for the machine, a label for the person, each with its own length and register.

**codescout:** missing. No codescout tool schema read on 2026-12-13 (the 15 tools of this session) has a label field for a person. The nearest field, `run_command` `effect`, says "Telemetry only; takes no lock."

## Closed

Operator, 2026-12-13: the client renders the call; codescout owns no UI line, so a label field for a person has no reader.
