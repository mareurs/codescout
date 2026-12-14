## Subagent semantics

- Claude Code (with the companion plugin) and OpenCode: a subagent may `activate`. It moves only
  that subagent, and its later calls need no `workspace=`. The response says `moved: this
  subagent`. A subagent that reads `moved: every caller` was not identified: the move affected
  everyone.
