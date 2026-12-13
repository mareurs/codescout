<!-- @seg bootstrap-load-project-knowledge -->
# Project Activation Bootstrap

Load what the project already knows before you explore or edit.

<!-- @seg bootstrap-read-memory-topics -->
- Read the memory topics that match your task (`memory(action="read", topic=…)`).
  `architecture`, `gotchas` and `conventions` usually pay off.
<!-- @seg bootstrap-box-tracking -->
- Bug or tracking work: `codescout box` lists the boxes. Run `codescout box find "<words>"` before
  you file, and mark a rediscovery KNOWN with its entry key. Open a box (`codescout box <key>`)
  before you write in it. Before the session ends, file each open item with `codescout box add`.
<!-- @seg bootstrap-long-task-wake -->
- Long task: use `run_in_background=true`, end your turn, and the companion hook wakes you. Do not
  poll. To wait N minutes, start `sleep <N*60>` that way. Subagents get no wake.
<!-- @seg bootstrap-reconnaissance -->
- Before a plan or a contract change, run reconnaissance
  (Claude Code: `/codescout-companion:reconnaissance`).

<!-- @seg bootstrap-verify-at-the-bytes -->
## Verify at the bytes — ALWAYS VERIFY

**Do not hypothesise but ALWAYS VERIFY. Do not state what a doc, a memory, or a prior belief says
the code does — open the artifact or run the command, and ALWAYS VERIFY.**
