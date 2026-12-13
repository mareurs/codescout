---
kind: entry
status: current
title: A model reads the librarian and box guides, after a doc call or when it asks for scribe
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: a model that tracks work
status_since: 2026-12-13
anchors:
- src/prompts/guides/librarian.md sha256:4de1b64632a2947d15cf2ce6f01942e46fac2d6dca5428777915e8734ee72fd8
- src/prompts/guides/tracker-conventions.md sha256:dae7b11290b29942f01998684e1c4b997a4aee9cfa920b88aba1f6108de681cc
- src/prompts/guides/scribe.md sha256:1518c5a4b7b5faf6cbfa051857d7dece14a595e537eed45cfd9d195faab28659
---

**When:** `librarian` and `tracker-conventions` follow a `doc` or `librarian` call: `LibrarianAdapter::relevant_guide_topic` (`src/tools/librarian_adapter.rs:245`) returns `progressive-disclosure` for an overflowing result and otherwise `librarian_content_topic(result)`. `librarian.md` ships only the section its `serves:` line names for the call (`doc.find`, `doc.update`, `librarian.doctor` and others). `scribe` has no trigger: it is pull-only (`PULL_ONLY_GUIDE_TOPICS`, `src/prompts/mod.rs:567`), reached by `get_guide("scribe")`, the companion hook and the fork's brief.
**Fed by:** nothing at run time: static files.
**Holds / Must not hold:** `librarian.md` holds the artifact model and the write rules for `doc`; `tracker-conventions.md` holds the box layout and the citation grammar in at most 1,024 B (`tracker_conventions_is_one_small_undeclared_topic`); `scribe.md` holds when to hand a tracker job to a fork, the launch and the contract. Must not make `tracker-conventions.md` larger than one small block, because it ships whole.
