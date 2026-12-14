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

## Update 2026-12-14 21:38 EET (19:38 UTC): the proxy no longer strips Edit and Write

The operator changed STRIP_TOOLS in /home/marius/agents/llm-proxy/.env (line 20) to `ListAgents,ScheduleWakeup` and restarted llm-proxy.service (new pid 2322720; its /proc environ holds the new value). Edit, Write and Monitor now reach the model in the five profiles that use the proxy (.claude, .claude-sdd, .claude-kat, .claude-stef, .claude-albert; .claude-codemode does not use it as far as settings.json and .bashrc show). The restart changed the tool list of every live session, so each lost its prompt cache once.

Probe 3 (19:40 UTC, same prompt as probe 2, `claude -p`, .claude-stef, cwd claude-plugins): rows 112926 native:Write 24 ms and 112927 native:Edit 23 ms, both success, input_json {"path": ".codescout/native-probe.txt"}, deliveries [] (nothing anchored to that file). The file ended as `probe line two`; the probe file was removed. So the native Edit and Write path runs and is recorded. Not checked: a delivery on Edit or Write (needs a file with an anchored entry), and Monitor.

Statistics: in claude-plugins, edits now appear as native:Edit and native:Write. s2_live_measure.py ignores them until Release B; the codescout root is not affected because the key is on only in claude-plugins. The first paragraph's consequence (1) above no longer holds; (2) is settled.
