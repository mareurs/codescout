---
kind: entry
status: fixed-verified
title: Codex drops the result of a foreground run_command after 300 seconds despite a longer timeout_secs
created: 2026-12-15
entry_kind: friction
friction_kind: latency
log:
- '2026-12-15 inbox created codescout:anonymous'
- '2026-12-21 inbox -> open codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
- '2026-12-21 open -> fixing codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
- '2026-12-22 fixing -> fixed-verified codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
severity: low
status_since: 2026-12-22
tool: run_command
---

A worktree test run passed timeout_secs=650 to run_command. Codex returned "timed out awaiting tools/call after 300s", with no exit code or output handle. The Rust test executable had already started. A focused invocation of that executable returned its result, and the longer verification was restarted in background mode to retain its output. The command deadline and the client transport deadline are separate here.

**Checked 2026-12-21:** the server does not cause it: `run_command` is exempt from the server-level `tool_timeout_secs` (`tool_skips_server_timeout`, src/server.rs), so `timeout_secs=650` is honored server-side. The 300 s is Codex's own per-call deadline. No recurrence found in the local Codex sessions or logs.

**Suggested fix:** one sentence in the `run_command` tool description: a client may cut the call before `timeout_secs` (Codex: 300 s); for a run over about 250 s use `run_in_background`. Done in f39823ccb on branch run-command-client-deadline (the timeout_secs schema text; 518 run_command tests pass), merged to experiments in cfda66a17, not pushed, in no release. Left to verify: a Codex session reads the new schema text (then fixed-verified).

**Live test 2026-12-21 (codex-cli 0.179.0, gpt-5.6-luna, codescout from target/release with the new schema, prompt: run `sleep 290; echo finished` with run_command):** the agent did NOT use run_in_background. Call 1 had no timeout_secs (the 30 s default cut it); call 2 set timeout_secs=300 and waited; the result came back after 290 s with no client cut, because 290 s is below Codex's 300 s. So the schema sentence did not change the choice for this model on a command over 250 s, and the 300 s client cut itself is still not reproduced. Next: rerun with `sleep 400` to see whether the client cuts and what the agent does; judge the sentence on that.

**Second live test 2026-12-21 (same setup, `sleep 400`):** the 300 s client cut is reproduced. Call 1 had no timeout_secs (30 s default cut it). Call 2 had timeout_secs=450 in the foreground and the MCP call failed at about 300 s. Only then did the agent say the maximum was 300 s and start the same command with run_in_background=true. So the agent reaches run_in_background after the failure, never before it: the schema sentence did not steer it (whether Codex shows parameter descriptions to the agent is not checked). The final 'finished' it reported is not checked against the job's output: the whole run took about 6 min, less than the 400 s job plus the 300 s lost call.

**Server refusal 2026-12-22:** since the schema text alone did not steer the agent, `run_command` now refuses, before it starts, a foreground call with timeout_secs over 250 from a client whose `clientInfo.name` contains "codex"; the error hint says to repeat it with run_in_background=true or to lower timeout_secs. Other clients and background calls are unchanged. Commit 8249fff13, merged to experiments in 2d94c4b38 (not pushed, in no release). Checked: 521 run_command tests pass (3 new: name match, the 250/251 boundary, a wire test over rmcp's transport); a mutation (client_name() replaced by None) fails the wire test. No gate run on the merged tree. Left to verify: a real Codex session gets the refusal on a long foreground call and then uses run_in_background (then fixed-verified). A padded `timeout_secs=300` on a short command is also refused; the 250 threshold is a choice, not a measurement.

**Third live test 2026-12-22 (codex-cli 0.179.0, gpt-5.6-luna, binary built from experiments at 2d94c4b38, `sleep 400`): verified.** Call 1: foreground, timeout_secs=450 → refused at once ("this client cuts a tool call at 300 s"), no 300 s lost. The agent read the hint and repeated it with run_in_background=true (@bg_*), then polled with `sleep 250; tail` (timeout_secs=260, refused again, a padded wait), lowered it to 250 and 170 (both accepted), and the last poll returned `finished` with exit 0. Whole run 7 min 34 s. Side effect to know: an agent that waits with a long `sleep N; tail` poll is also refused over 250 s, and it adapted in one call.
