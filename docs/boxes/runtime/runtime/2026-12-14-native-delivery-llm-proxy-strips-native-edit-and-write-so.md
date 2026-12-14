---
kind: entry
status: open
title: 'native-delivery: llm-proxy stripped native Edit and Write (lifted 2026-12-14); probes 2-5 of the native path'
created: 2026-12-14
entry_kind: note
log:
- '2026-12-14 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-14 edited:title codescout:75840d0b-294c-4395-8871-c0310db04460'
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

Probe 4 (19:45 UTC, `claude -p`, .claude-stef, cwd claude-plugins): one native Edit of codescout-companion/hooks/subagent-guidance.mjs, a file with an anchored entry. Row 112947: native:Edit, 53 ms, success, deliveries_json holds engine `anchored-entries` with the key `anchored:knowledge/patterns/2026-11-24-a-result-too-large-for-the-context-becomes-a-pointer-and-a`. The session quoted the delivered block (`box entries anchored at codescout-companion/hooks/subagent-guidance.mjs ... knowledge/patterns 2026-11-24-a-result-too-large-...`) as extra context that came back with the Edit result, so the text reaches the model, not only the database. The file was restored with `git checkout`; the working tree of claude-plugins was clean afterwards. Delivery is now shown for native Read (row 112897) and native Edit (row 112947); for native Write only the row is shown (probe 3). The 53 ms against 23-28 ms of the rows without delivery is a gap of one probe; its cause is not checked. Still open: p50 and p95 of latency_ms after one working day (precondition (i), about 150 ms), and Monitor with the proxy no longer stripping it.

Probe 5 (19:50 UTC, `claude -p`, .claude-stef, cwd claude-plugins, proxy no longer stripping Monitor): the tool list held Edit, Write, Read and mcp__codescout__run_command; Monitor was not in it at first and ToolSearch `select:Monitor` loaded it, so it is a deferred tool and now reaches the model. A Monitor call (`echo monitor-probe`) was refused by the plugin (`monitorRefused` in register.ts) with: "Monitor is not used here. For a long job call run_command(command, run_in_background=true), then end your turn: the codescout-companion hook wakes the session when the job ends. Do not poll. In a subagent, where no wake arrives, run the command in the foreground with timeout_secs." No row was written to usage.db. So with STRIP_TOOLS lifted for Monitor, the guard still steers the agent to run_command.
