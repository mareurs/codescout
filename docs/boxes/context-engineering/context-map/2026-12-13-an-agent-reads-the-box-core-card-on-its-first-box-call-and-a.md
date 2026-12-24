---
kind: entry
status: current
title: An agent reads the box core card on its first box call, and a box's open view on opening it
anchors:
- src/cli/boxes/core.rs#CARD sha256:cf7ac73e07c6f8153ece571b26930666a81260964f6b9e27d416cde64d97f7ff
- src/cli/boxes/mod.rs#with_core sha256:9cf2fa42ca0c2e6e23c6903ba1912436a505d21d24a1bc8651ccdf1c28dd73f4
- src/cli/boxes/open.rs#open_box sha256:7f9747d58e7c696adc025b3f9c31eea73ec71bbdf16ed0669b7f6a823ae0ab11
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-21 current confirmed codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-24 current confirmed codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
reader: any agent that runs codescout box, from the first call of its session
ships: all
status_since: 2026-12-24
---

**When:** the first box call of a session prints the `CARD` before its answer, and later calls print the core line (`with_core`, `src/cli/boxes/mod.rs`). A compaction does not print it again (`re_arm_box_ledgers`, `src/tools/guide_ledger.rs`): the agent still holds the pattern, and a card in front of its next answer cuts the answer off; a `/clear` does. `codescout box <key>` with no verb opens the box (`open_box`, `src/cli/boxes/open.rs`): the schema, the verbs, the hot view, the memories, then the readme body. A readme that this session printed already is not printed again unless `--full`; `--json` prints it every time.
**Fed by:** the `CARD` const (`src/cli/boxes/core.rs`; its comment says at most 1150 bytes, held by a test); the collection `readme.md` (frontmatter and body, merged with its template); the box's own verbs and scripts; the hot view with its `hot_cap`; the memories of the box.
**Holds / Must not hold:** holds the verbs every box has, then what this box adds. Must not exceed the card's byte cap: a line added needs another shortened. Must not name a verb that a box does not have. An agent that reads only the card learns the core; the box's rules come from the open view.

## Reaffirmed

2026-12-21: a compaction no longer re-arms the card; entry text updated in af2854cfd

2026-12-24: Knowledge Graph Slices 1-4 updated core.rs#CARD (1,144 B <= 1,150 B cap, adding graph/--ready/--garden) and open.rs#open_box (transitive unblock fanout in hot view) while preserving the first-call core card and box open view surface. Anchors re-hashed.
