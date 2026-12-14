Box writes run from a linked worktree of an opted-in checkout too, in its own folder, whatever
the box's `commit` mode, but not `add` or `edit` with `--attach --hidden` or a `promote` of an
entry with local files. An unbatched `commit: new-entries` add commits on the worktree's
branch. A `commit: batched` box records in that worktree's own state folder
(`.codescout/box/state/batched/`), and a flush there commits on the worktree's branch. A
pending entry is not in that branch until the flush: run `codescout box flush` before you merge
that branch. Only `codescout box` records: the MCP `memory` tool writes the entry file and
commits nothing.

