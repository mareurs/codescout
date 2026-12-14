## Anti-patterns

- **A handle given to a non-codescout reader** (the harness's file-read tool, `cat`). Handles
  live only in codescout's server, so only codescout's `read_file`, `run_command` and `grep`
  resolve them.
