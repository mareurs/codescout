---
kind: entry
status: fixed-verified
title: index verify orphan-memory hint names memory forget, which needs a UUID and is not advertised
closed: 2026-11-28
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:9e18b9f7-9b46-487b-adf7-7e38a02719e6'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9e18b9f7-9b46-487b-adf7-7e38a02719e6
severity: low
status_since: 2026-11-28
tool: index
---

The index(action=verify) memories hint for an orphan point says: Drop with memory(action=forget) followed by topic names. The forget arm (src/tools/memory/mod.rs) requires a UUID id, not a topic name. The memory tool description does not list forget either, so an agent following the hint has no valid call. memory(action=delete, topic=<name>) removed the orphan point: a later verify showed orphan_count 0 and in_store equal to on_disk. The hint text is built in src/tools/semantic/index.rs. Suggested fix: name the call that works for a topic, or print the UUID that forget needs.

## Closed

Fixed in 1f4ed1cf2 (patch-id f40b078b3627) on experiments, reviewed by an Opus reviewer and green in the gate: Verified: memory_coverage_hint named memory(action='forget'), which needs a UUID id and rejects topic names. The orphan clause now says memory(action='delete', topic=<name>). I tightened the test hint_reports_missing_and_orphans_together to require "memory(action='delete'" and to forbid "forget". Th
