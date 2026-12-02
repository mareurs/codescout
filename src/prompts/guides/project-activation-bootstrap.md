# Project Activation Bootstrap

You just activated a project. Load what it already knows before you explore or edit.

## Phase 0 — load what the project already knows (do FIRST)

- `memory(action="list")`, then read the topics matching your task.
  `architecture`, `gotchas`, and `conventions` usually pay off.
- Bug or tracking work: `codescout box` lists this project's boxes. Search with
  `codescout box find "<words>"` before you file, and do not file a known item again.
  A rediscovery is marked KNOWN and cites the entry key. Open a box (`codescout box <key>`)
  before you write in it: its readme holds the entry rules. Before the session ends, file each
  open item that no box takes with `codescout box add`.
- Long task: use `run_in_background=true`, end your turn, and the companion hook wakes you.
  Do not poll. To wait N minutes, start `sleep <N*60>` that way. Subagents get no wake.

## Verify at the bytes — ALWAYS VERIFY

A finding cites lines you read (`symbols include_body` / `read_file`) or output you saw, not a
grep hit, a doc or a memory. A claim about how a tool behaves needs the call run once. A doc
the code contradicts is itself a finding.

## Before you plan or touch a contract — run reconnaissance

If you will write a plan or change a struct / function signature / API contract,
read the real symbols and tool output first, and record any gap you find.

- Claude Code: `/codescout-companion:reconnaissance` does this.

## When you dispatch subagents — brief them

Pass what you loaded: memories read, open bugs, prior results. Say which of them the
subagent must read again, because your context is not theirs (Iron Law 6).
