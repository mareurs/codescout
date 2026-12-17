---
kind: entry
status: landed
title: A server killed while a background pipe runs leaves its codescout-unfiltered-* and codescout-producer-status-* files in the temp dir
claimed_by: claude-session-2026-12-17-triage
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 taken -> landed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:unverified codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
unverified: The sweep is tested on a temp directory only; no live server was SIGKILLed mid-job to watch the real files go. Discharge with CLEARED after that run.
---

**Summary:** since `443dbd893` a background `cmd | filter` splices the capture. Its capture file (`codescout-unfiltered-*`), producer-status file (`codescout-producer-status-*`) and, from the stop-tee fix on, `tee`'s pid file (`codescout-tee-pid-*`) are `TmpfileGuard`s held by the supervisor task, and only their drop removes them. A server that is killed (SIGKILL, OOM, a crash) before the job ends runs no drop, and no sweep removes them: `sweep_loose_logs` (`src/tools/job_record.rs:514`) takes only names that start with `codescout-bg-` and end with `.log`.

**Symptom:** none observed yet; derived from the code. A capture file is bounded by `ulimit -f` at the store limit (4 MiB), so each leak is at most that size plus one small status file.

**Reproduction:** start `run_command("sh -c 'while :; do echo x; sleep 1; done' | grep -m1 never", run_in_background=true)`, kill the codescout server with SIGKILL, then list `codescout-unfiltered-*` in the temp dir.

**Root cause:** the foreground path has the same files, but its timeout bounds the window. A background job has no timeout, so the window is the whole job.

**Fix:** let the stale sweep also take `codescout-unfiltered-*` and `codescout-producer-status-*` files that no process holds open and that are older than the loose-log age, or record their paths in the `JobRecord` so the record rules remove them with the log.

**Landed 2026-12-17** (`f9316736a`, merged in `e192323bd`): the first of the two fixes, the sweep by name. `sweep_loose_side_files` (`src/tools/job_record.rs`) takes `codescout-unfiltered-*`, `codescout-producer-status-*` and `codescout-tee-pid-*` under the rules of `sweep_loose_logs` with nothing recorded, and `run_housekeeping` passes `RECORD_MAX_AGE` (7 days) for them: a running job holds its capture open through `tee` but neither its pid file nor its status file, so the 24 h `LOG_MAX_AGE` could take those from a job that runs past a day. Not done: the process-group kill of the second paragraph of **Also**, and a live reproduction with a SIGKILLed server (the tests use a temp directory).

**Tests added:** `sweep_loose_side_files_removes_an_old_capture_status_and_pid_file_nobody_holds`, `..._keeps_a_file_younger_than_min_age`, `..._keeps_a_file_a_process_holds_open`, `..._ignores_other_names_symlinks_and_directories`, `..._takes_nothing_when_the_dir_cannot_be_canonicalized_and_an_open_set_exists` (`src/tools/job_record.rs`) and `housekeeping_removes_an_old_side_file_of_a_killed_servers_background_pipe` (`src/tools/output_buffer.rs`). Four of the six failed against a stub that returned 0; the other two pin behaviour that stays. Gate green on the branch tip.

**Also (review of `443dbd893`, 2026-12-14):** a kill of the job's recorded pid (the shell) ends `child.wait()` while the pipeline's subshells still run. The supervisor stores a partial capture and drops the guards, and the producer wrapper, still alive, then writes the status file again, which nothing removes. Measured in a shell: `sh -c "{ sleep 2; s=$?; echo $s >| st; exit $s; } | cat" &`, `kill $P`: exit 143, `st` absent, then present 2.5 s later. A fix can kill the job's process group, not its pid, or sweep these names. Separately, the supervisor reads and redacts the capture (up to the read bound) inside the tokio task, which blocks a worker thread; `spawn_blocking` would move it off.

**Resume:** decide between the two fixes; the record route reuses `sweep_stale`'s owner rules.

## Fix provenance

- **SHA:** `f9316736a6845bfd52e2f48b5951936bca9481a4` (`experiments`)
- **patch-id:** `531015cf9818cf118583317aeb4ef2b7c7a956d5`
