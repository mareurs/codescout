---
kind: entry
status: inbox
title: Buddy status can resolve a peer Codex session
created: 2026-11-27
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-11-27 inbox created codescout:anonymous'
severity: med
status_since: 2026-11-27
tool: buddy:source-command-status
---

With the installed Buddy 0.12.6 and stock Codex CLI 0.172.0, the qualified migrated skill loaded and Codescout workspace status completed. When a second live Codex process started in the same checkout, Buddy status in the first selected that second session's state even though the command had the first session's Codex IDs.

Source fix: `claude-plugins:7277d991ade5f16c23f1e13676525689e69c237e`. The fix passed all 590 Buddy tests and the controlled two-session replay with the shared pointer still naming the peer. The installed package awaits a Buddy release. Owner report: `2026-11-27-buddy-status-selects-another-live-codex-session-in-the-same` in claude-plugins.
