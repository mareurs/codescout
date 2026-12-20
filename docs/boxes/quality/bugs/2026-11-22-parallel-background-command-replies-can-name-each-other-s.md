---
kind: entry
status: wontfix
title: Parallel background command replies can name each other's job handles
closed: 2026-12-20
created: 2026-11-22
entry_kind: bug
last_observed: 2026-11-07
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-26 open -> zombie codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:last_observed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-20 zombie -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
unverified: Not reproduced. The server's own binding of handle to command is pinned by a test and seen right on one live pair from Claude Code. The transport and the Codex client, where it was observed, were not tested.
---

## Symptom (Effect)

Two independent run_command calls were started concurrently through Promise.allSettled: docker system df returned @bg_000000cf and the du command returned @bg_000000d0. Later tail responses bind cf to `du -x -h --max-depth=1 /home/marius/.cache/codescout-resident /home/marius/work/claude/setup-ab-data /tmp`, and d0 to `docker system df`. Both command labels and complete outputs were inspected; no count or cleanup decision was inferred from the wrong assumed command. Root server455879. The concurrently active campaign @bgcc was started sequentially and is separately pinned by its record/PID.

## Evidence

Original paired tool replies are in this thread's rollout. Later persisted records `/tmp/codescout-bg/455879-a720241d-bg_000000cf.json` and corresponding d0 record retain the actual command bindings; tail outputs label their own commands. This is one observed pair, not a measured frequency or proven source root cause.

## Workaround

Start background operations sequentially. Before reading or acting on a background job, verify the record's command, owner server and PID rather than trusting invocation adjacency. No tool production changes in this cleanup.

## Resume

**Not reproduced in the server, 2026-11-07.** Read by code: `spawn_background_command` (`src/tools/run_command/inner.rs`) takes one `ref_id` from `OutputBuffer::store_background` and uses it for the stored job, for the record file path and for the reply. The three come from one call, so the server has no step where one call can return the handle of another.

Two checks, both without a swap:
- Test `concurrent_background_calls_each_get_the_handle_of_their_own_command` (`src/tools/run_command/tests.rs`, commit `2abaca44a`). It starts 20 concurrent pairs through `run_command_inner`. For each reply it checks the job behind the handle, the record file and the hint. It has no red phase and no mutant: there was no defect to make it fail on.
- Live, one pair, Claude Code client: `echo live-marker-A` returned `@bg_00000005` and `echo live-marker-B` returned `@bg_00000006`. `tail` on each handle printed its own marker and named its own command.

**What this does not cover.** The report came from a Codex thread that used `Promise.allSettled`. The test bypasses the MCP transport. One live pair is not a frequency. The open suspect is the pairing of replies to calls in that client or in the transport, not the server's handle allocation. To test it, repeat the pair from a Codex session, or send many concurrent pairs through the stdio transport.

Until then keep the workaround: verify a job's command in its record before acting on its output.

## Codex Code Mode retest (2026-11-28)

From a live Codex thread, launched 12 pairs of distinct marker commands through Promise.allSettled, using an individual run_command call for each command. Compared each returned handle with its persisted job record and the record's command with the submitted command. All 24 records agreed with their calls and had exit code 0. The 20 retained logs contained their expected markers. The four earliest handles and log files were unavailable after the batch, consistent with the 20-entry retention limit in OutputBuffer::store_background.

Ran four more pairs and read each handle separately before starting the next pair. All eight reads returned the expected handle, command, and stdout marker. The original swap did not recur in either batch. Keep the original observation and zombie status. The probes do not identify what happened in the original session.

## Closed

Not reproduced; closed wontfix on 2026-12-20 after a read of HEAD. spawn_background_command (src/tools/run_command/inner.rs:143) takes one ref_id from store_background and that same ref_id names the record file and fills the reply hint (:178-183, :272-283), so the server has no step where one call returns another call's handle. Test concurrent_background_calls_each_get_the_handle_of_their_own_command (src/tools/run_command/tests.rs:1803, 2abaca44a): 20 concurrent pairs, and a live Codex retest on 2026-11-28 of 12+4 pairs saw no swap. The original swap is unexplained; the suspect is client or transport pairing. Re-open only with a retained raw call/response pair that shows a swap.
