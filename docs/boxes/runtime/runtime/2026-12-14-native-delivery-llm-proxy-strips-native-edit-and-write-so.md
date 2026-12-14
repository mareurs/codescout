---
kind: entry
status: open
title: 'native-delivery: llm-proxy strips native Edit and Write, so the key cannot reach them on this machine'
created: 2026-12-14
entry_kind: note
log:
- '2026-12-14 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-14
topics:
- native-delivery
---

Probe 2 (2026-12-14 19:32 UTC): a headless `claude -p` session in claude-plugins was told to create and edit a file with the native Write and Edit tools. It reported that Write and Edit were not in its tool list, used codescout create_file and edit_file instead, and no native:Edit or native:Write row was written. The probe file was removed afterwards.

Cause, verified: the llm-proxy at localhost:8082 (pid 1927, /home/marius/agents/llm-proxy) runs with STRIP_TOOLS=Monitor,ListAgents,Edit,Write,ScheduleWakeup (read from /proc/1927/environ), and the .claude-stef profile sends its requests through it (ANTHROPIC_BASE_URL=http://localhost:8082 in its settings.json env). The proxy removes those tool schemas from every request body (src/passthrough.rs). Read is not stripped, which is why native Read works.

Consequences for native delivery: (1) The key native_tools can lift the plugin's refusals for Edit and Write, but a session behind this proxy never sees the native Edit or Write, so no native:Edit or native:Write rows appear and the S2 EDIT set {edit_code, edit_file, create_file} stays correct for these sessions. (2) Phase 2 and Release B only reach Edit and Write on this machine if STRIP_TOOLS drops Edit and Write: a machine setting the operator owns, not changed here. (3) Which profiles use the proxy was verified for .claude-stef only. Parent entry: [[2026-12-14-native-delivery-native-tools-key-is-on-in-claude-plugins]].
