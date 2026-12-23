---
kind: entry
status: inbox
title: 'Codex refusal of a foreground run_command: a padded sleep N; tail poll is refused again, the text does not say to keep timeout_secs at 250 or less'
created: 2026-12-23
entry_kind: friction
friction_kind: hint-ineffective
log:
- '2026-12-23 inbox created codescout:f8aaf596-abf8-4804-9e1e-3611adbc35cc'
severity: low
status_since: 2026-12-23
tool: run_command
---

**What happened (real Codex session 2026-12-22, codex-cli 0.179.0, gpt-5.6-luna):** after the server refused `sleep 400` in the foreground, the agent moved it to `run_in_background=true` and then polled with `sleep 250; tail ...` and `timeout_secs=260`. That poll was refused too, because 260 is over the 250 s limit. The agent lowered `timeout_secs` to 250 and then to 170, and both calls were accepted. It cost one refused call and one turn. The full run is in `quality/frictions/2026-12-15-codex-drops-the-result-of-a-foreground-run-command-after-300`.

**Why:** the refusal says "not run: this client cuts a tool call at 300 s, so a foreground call with timeout_secs=N cannot return" and its hint says to repeat with run_in_background=true or lower timeout_secs to 250 or less. The text is written for the first case (a long command), not for a poll of a background job: a waiting command (`sleep N; tail`, `until ...; do sleep`) gets a `timeout_secs` a little over its own `sleep`, and that sum crosses 250.

**Idea, not decided:** reword the refusal so a poll is told the same thing in its own terms: "to wait on a background job, keep `sleep` plus `timeout_secs` margin at 250 or less". It is a small change in `src/tools/run_command/mod.rs` (`codex_foreground_cut_refusal`), with its test in `src/tools/run_command/tests.rs`. Not done because the agent already recovered in one call; worth doing only if a second Codex test shows the poll refusal again. The 250 s threshold itself is a choice, not a measurement.
