## Background jobs: when no wake arrives, and waiting on another process

**No wake arrives** when the plugin or its hook is absent, when another harness runs the session,
or when a subagent started the job. The record file is still written. Use your harness's timer
and read the job when it fires, or read the `record` JSON: `state` is `running`, `exited` or
`failed`, and `exit_code` is `null` for a signal death. The file is
`$TMPDIR/codescout-bg/<server pid>-<token>-<handle>.json`.

