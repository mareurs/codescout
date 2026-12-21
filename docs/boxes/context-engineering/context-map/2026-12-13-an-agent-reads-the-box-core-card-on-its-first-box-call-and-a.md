---
kind: entry
status: current
title: An agent reads the box core card on its first box call, and a box's open view on opening it
anchors:
- src/cli/boxes/core.rs#CARD sha256:fa50e5cf4061692a9911b157f753ebacf4a42263757b9f94f8fed55ce5e3f2f8
- src/cli/boxes/mod.rs#with_core sha256:9cf2fa42ca0c2e6e23c6903ba1912436a505d21d24a1bc8651ccdf1c28dd73f4
- src/cli/boxes/open.rs#open_box sha256:e02d8921a76e02a09bd454d0a1f76c16cd77c541fd1a8b90c11369073821116a
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-21 current confirmed codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
reader: any agent that runs codescout box, from the first call of its session
ships: all
status_since: 2026-12-21
---

**When:** the first box call of a session prints the `CARD` before its answer, and later calls print the core line (`with_core`, `src/cli/boxes/mod.rs`). A compaction does not print it again (`re_arm_box_ledgers`, `src/tools/guide_ledger.rs`): the agent still holds the pattern, and a card in front of its next answer cuts the answer off; a `/clear` does. `codescout box <key>` with no verb opens the box (`open_box`, `src/cli/boxes/open.rs`): the schema, the verbs, the hot view, the memories, then the readme body. A readme that this session printed already is not printed again unless `--full`; `--json` prints it every time.
**Fed by:** the `CARD` const (`src/cli/boxes/core.rs`; its comment says at most 1150 bytes, held by a test); the collection `readme.md` (frontmatter and body, merged with its template); the box's own verbs and scripts; the hot view with its `hot_cap`; the memories of the box.
**Holds / Must not hold:** holds the verbs every box has, then what this box adds. Must not exceed the card's byte cap: a line added needs another shortened. Must not name a verb that a box does not have. An agent that reads only the card learns the core; the box's rules come from the open view.

## Reaffirmed

2026-12-21: a compaction no longer re-arms the card; entry text updated in af2854cfd
