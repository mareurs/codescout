# Workspace state

The codescout server holds one active project per process, the default for every caller of that
server. `workspace(action="activate", path=…)` by the main agent moves it; by a subagent it moves
only that subagent (§ Subagent semantics). `workspace=<absolute path>` on a single call pins that
call instead.

