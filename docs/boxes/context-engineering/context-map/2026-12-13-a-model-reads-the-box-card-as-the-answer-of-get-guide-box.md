---
kind: entry
status: current
title: A model reads the box card, as the answer of get_guide("box")
anchors:
- src/tools/guide.rs#box_topic_body sha256:a80a62c06ed07c7247f133ee077f7432cf39e187b734e82a6582f1ed1b929ff3
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model that tracks work
ships: all
status_since: 2026-12-13
---

**When:** on `get_guide(topic="box")`, the topic that `server_instructions` names for tracking work (`src/prompts/source.md`, § Deeper guidance). The answer is always inline, never a buffer (`force_inline`, `src/tools/guide.rs`). A parent call then records that the card was seen (`stamp_box_card`), so the next `codescout box <key>` prints one core line, not the card.
**Fed by:** `box_topic_body` (`src/tools/guide.rs`): the card as the running binary prints it, from `crate::cli::boxes::core::help_text`, then the `## Citing` part of the `tracker-conventions` guide. The card cannot drift from the binary.
**Holds / Must not hold:** holds the box card and the citation grammar. Must not hold a second copy of the grammar: `tracker-conventions` stays its one home ([[2026-12-13-a-model-reads-the-librarian-and-box-guides-after-a-doc-call]]). Only the parent principal stamps the card; a subagent shares the parent's box ledger and the parent may not have seen it.
