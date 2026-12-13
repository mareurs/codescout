---
kind: entry
status: open
title: A refusal says the next call, and the agent is told to follow the refusal's own sentence
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/read_artifact, pages guide
status_since: 2026-12-13
surface: guide
---

**Valid:** dated 2026-12-13

**Quote:** Pages guide: "Do what the refusal's error sentence says." `read_shared_artifact`: "call this tool only once a refusal or note of this server has named it for the artifact."

**Pattern:** the refusal is an instruction channel. It routes to the right tool only when the case arises, so the main description stays short.

**codescout:** has. `docs/conventions/what-codescout-owes-an-agent.md`: "A refusal does the job or hands over the exact next call." The `run_command` schema: "acknowledge_risk … Prefer @ack_* handle from the rejection."
