---
kind: entry
status: inbox
title: Buddy does not record native Codex skill activation
created: 2026-11-27
entry_kind: friction
friction_kind: silent-failure
log:
- '2026-11-27 inbox created codescout:anonymous'
severity: med
status_since: 2026-11-27
tool: buddy skill ledger
---

A new stock Codex session injected the full installed Codescout Companion 1.23.12 reconnaissance skill. The Codex rollout preserved its name and path in a native skill message. Buddy 0.12.6 produced an empty ledger even when its scanner read the completed rollout through EOF. Its positive control recorded the same skill from the legacy Skill tool event.

Owner report: `2026-11-27-buddy-skill-ledger-omits-skills-injected-natively-by-codex` in claude-plugins. The measured gap was the ledger entry. Source fix `claude-plugins:6a9f43b5d022b4a54965c67bb76deb12db27f953` now records the matching native skill metadata. All 592 Buddy tests passed. In a stock Codex cold-resume replay, the temporary candidate package recorded exactly one activation, while the installed Buddy 0.12.6 package recorded none. The installed package awaits a Buddy release.
