2. **Do other work, or end the turn.** With the codescout-companion plugin a hook
   watches the job's `record` and wakes the idle session when the job ends. The wake text reads
   `codescout background job @bg_N ended: exited 0 after 20s. Read it with run_command("tail -50 @bg_N").`
   `exited` carries the exit code; `terminated by signal` means the job was killed; `failed` means
   it could not be started or tracked. After 120 minutes a still-running job wakes you once with
   `is still running`, and that wake ends the watcher. Then run one `run_command` that names the
   handle (for example `run_command("tail -1 @bg_N")`) and end the turn: that read starts a new
   120-minute watcher. Without it no wake arrives when the job ends. Repeat after each
   `is still running`. The plugin also reports a job that ended unannounced at your next prompt.
