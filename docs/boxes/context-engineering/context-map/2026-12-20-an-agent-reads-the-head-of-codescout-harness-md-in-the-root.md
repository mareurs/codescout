---
kind: entry
status: current
title: An agent reads the head of .codescout/harness.md, in the root view that a bare codescout box call prints
anchors:
- src/cli/boxes/open.rs#root_head sha256:f29e1c67b3bb2b4914c556aaa5c6b199b6939389d2484babb817d03b9f02c04a
- src/cli/boxes/skeleton/root-index.md sha256:df6cb52f60dcc3d7625314abe4f7619057eae6ec484cf02adcf6d9850a847167
created: 2026-12-20
entry_kind: surface
log:
- '2026-12-20 current created codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-21 current confirmed codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
reader: an agent that runs a bare codescout box
ships: all
status_since: 2026-12-21
---

**When:** a bare `codescout box` prints the root view (`root_head` in `src/cli/boxes/open.rs`): the first paragraph of the index, clipped at `INDEX_HEAD_BYTES` (600), the line `(the rest: .codescout/harness.md; sections: <the `## ` headings in file order>)` (`index_sections`, at most `INDEX_TOC_BYTES`, 180 bytes, the names that do not fit end the list as `+N`; with no heading the line is `(the rest: .codescout/harness.md)`), then the root ledger and one line per box. A missing index gives the one line `The root index .codescout/harness.md is missing.` The whole view is bounded by `ROOT_VIEW_CAP` (4,000 bytes). The first box call of a session prints the card first ([[2026-12-13-an-agent-reads-the-box-core-card-on-its-first-box-call-and-a]]).
**Fed by:** `.codescout/harness.md`, the file of the repository, read by `first_paragraph` (headings skipped). A project that has none gets `src/cli/boxes/skeleton/root-index.md` on its first bare call (`make_index`, `src/cli/boxes/skeleton.rs`), so the paragraph exists in every project; the boxes' readmes feed the box lines.
**Holds / Must not hold:** the first paragraph holds that `codescout box` is the entry point and that `codescout box add` files in `runtime/runtime` (`the_first_paragraph_of_this_repositorys_harness_index_fits_the_root_view_whole`, `src/cli/boxes/open.rs`). It must not pass 600 bytes: a clipped teaching line is lost. The pointer line holds the names of the sections, so an agent reads one by name without a call for the heading map (`the_pointer_to_this_repositorys_harness_index_names_the_sections_agents_ask_for`). The rest of the file is read only when an agent opens it; its sections summarise the box rules and point to `docs/conventions/box-harness-reference.md`. No byte cap bounds it; `the_harness_names_every_core_verb_and_the_count` (`src/cli/boxes/core.rs`) pins its sections `The core verbs` and `Add a verb`, and `no_advertising_text_names_a_non_public_guide` (`src/prompts/mod.rs`) reads it as a prompt surface.

## Reaffirmed

2026-12-21: root_head now prints the section names on the pointer line (25d19e2d1); the entry text was updated in the same commit
