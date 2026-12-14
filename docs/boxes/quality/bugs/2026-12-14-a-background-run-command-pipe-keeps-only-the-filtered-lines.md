---
kind: entry
status: fixed
title: 'A background run_command pipe keeps only the filtered lines: the producer''s stream is lost with no signal in the default Permissive mode'
closed: 2026-12-14
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-14 open -> landed codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-14 landed -> fixed codescout:83f69e80-d732-4bda-b086-0ade997e270e'
severity: med
status_since: 2026-12-14
---

**Summary:** `run_command(cmd | filter, run_in_background=true)` writes only the filter's output to the job log. The producer's unfiltered stream is kept nowhere, and no field says so. A foreground pipe with the same shape keeps the stream as `unfiltered_output`. Every agent and subagent is affected: in audit A-64, 10 of 10 plans without Iron Law 3 piped under `run_in_background` (codescout box `codescout/prompt-hamsa` entry `2026-12-14-a-64-iron-law-3-s-served-text-was-never-measured-c-cur-and`).

**Symptom:** `run_command("seq 1 50000 | grep 4999", run_in_background=true)` returned `@bg_00000010`; the job exited 0; its log `/home/marius/.cache/cc-tmp/codescout-bg-rlHMxj.log` holds 15 lines. The 50,000-line stream is not in any buffer, file or response field.

**Reproduction:** codescout 0.15.0 at `ee1b90921b01f014326621b45f59a5e3ccca054b`, `CODESCOUT_GUARDS` unset (Permissive). Run the call above, then `wc -l` the record's `log_path`.

**Root cause:** `spawn_background_command` (`src/tools/run_command/inner.rs:143`) sends the shell's stdout straight to the log file and runs before the tee step, so `inject_tee_in` never splices a capture into a background command. The spec `docs/superpowers/specs/2026-10-21-il3-run-to-completion-pipe-design.md:49,63` left this gap out of scope because the IL-3 refusal covered the unbounded background pipe (operator decision 2026-10-21, option 1). `d8c29a25d` (2026-11-22) made that refusal strict-only (`src/tools/run_command/mod.rs:502`), so in Permissive the unbounded background pipe now runs and loses the stream too.

**Evidence:** A-64 (2026-12-14, sonnet, n=10 per cell): with the served law 3, 4 of 10 S-exact plans still pipe under `run_in_background`; the candidate N3 raised it to 10 of 10. The prompt does not close this shape, and subagents never receive `server_instructions`.

**Fix:** splice the same capture into a background command: `spawn_background_command` asks `inject_tee_in` (one splice function, `tee_splice_point`, for both paths), the job keeps the capture path beside `log_path`, and the job's end names the unfiltered stream. The log stays the filter's output.

**Tests added:** in `src/tools/run_command/tests.rs`: `a_background_pipe_keeps_the_producers_stream_as_unfiltered_output` (RED: `producer_exit_code` was `None`), `a_background_wait_pipe_ends_when_its_filter_does` (RED: the record was still `Running` after 5 s, because the foreground's 4 MiB drain after the filter held a `... | grep -m1 ready` wait open; the background splice now drains nothing), `a_background_command_without_a_pipe_names_no_unfiltered_output` and `a_background_pipe_is_refused_only_when_the_capture_cannot_serve_it`. Three `guide_hint_tests` in `src/server.rs` that used a background pipe as a refusal now send `... | cat`.

**Resume:** fixed on `experiments` (merge `d36ca2fa9`), gate green on the branch. Not released. Open follow-up: when the server dies before a background job ends, its capture and producer-status files stay in the temp dir; the reaper sweeps only `log_path`.

## Fix provenance

- **SHA:** `443dbd893cba10968a487c07e2dffc5359e8ab3d` (`experiments`)
- **patch-id:** `a329ef81105d57f20143f7f1bd1b60a80a8c06fd`
- **SHA:** `478297f1bcaf372d621a991a65a36c4c72767dc4` (`experiments`)
- **patch-id:** `605bc25b08424bf4b6fe2ab5857a7e3822d91f34`
- **SHA:** `712dede8f9b6ae8d1a6445a99c255509e12af265` (`experiments`)
- **patch-id:** `686b53a8dd80ea4b9bd555adfd83e2d880d9aa5c`

## Closed

Fixed by 443dbd893 and 478297f1b, merged to experiments as d36ca2fa9: a background pipe gets the foreground capture with no drain after the filter, and its record and jobs entry name unfiltered_output and producer_exit_code once it ends.
