---
kind: entry
status: taken
title: A server killed while a background pipe runs leaves its codescout-unfiltered-* and codescout-producer-status-* files in the temp dir
claimed_by: claude-session-2026-12-17-triage
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

**Summary:** since `443dbd893` a background `cmd | filter` splices the capture. Its capture file (`codescout-unfiltered-*`), producer-status file (`codescout-producer-status-*`) and, from the stop-tee fix on, `tee`'s pid file (`codescout-tee-pid-*`) are `TmpfileGuard`s held by the supervisor task, and only their drop removes them. A server that is killed (SIGKILL, OOM, a crash) before the job ends runs no drop, and no sweep removes them: `sweep_loose_logs` (`src/tools/job_record.rs:514`) takes only names that start with `codescout-bg-` and end with `.log`.

**Symptom:** none observed yet; derived from the code. A capture file is bounded by `ulimit -f` at the store limit (4 MiB), so each leak is at most that size plus one small status file.

**Reproduction:** start `run_command("sh -c 'while :; do echo x; sleep 1; done' | grep -m1 never", run_in_background=true)`, kill the codescout server with SIGKILL, then list `codescout-unfiltered-*` in the temp dir.

**Root cause:** the foreground path has the same files, but its timeout bounds the window. A background job has no timeout, so the window is the whole job.

**Fix:** let the stale sweep also take `codescout-unfiltered-*` and `codescout-producer-status-*` files that no process holds open and that are older than the loose-log age, or record their paths in the `JobRecord` so the record rules remove them with the log.

**Tests added:** none yet.

**Also (review of `443dbd893`, 2026-12-14):** a kill of the job's recorded pid (the shell) ends `child.wait()` while the pipeline's subshells still run. The supervisor stores a partial capture and drops the guards, and the producer wrapper, still alive, then writes the status file again, which nothing removes. Measured in a shell: `sh -c "{ sleep 2; s=$?; echo $s >| st; exit $s; } | cat" &`, `kill $P`: exit 143, `st` absent, then present 2.5 s later. A fix can kill the job's process group, not its pid, or sweep these names. Separately, the supervisor reads and redacts the capture (up to the read bound) inside the tokio task, which blocks a worker thread; `spawn_blocking` would move it off.

**Resume:** decide between the two fixes; the record route reuses `sweep_stale`'s owner rules.
