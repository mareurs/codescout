---
kind: entry
status: current
title: An agent reads the head of .codescout/harness.md, in the root view that a bare codescout box call prints
anchors:
- src/cli/boxes/open.rs#root_head sha256:46d8c0f434be08200f1853ce315f0e385848a3535c667f38a13c953a1565c930
- src/cli/boxes/skeleton/root-index.md sha256:df6cb52f60dcc3d7625314abe4f7619057eae6ec484cf02adcf6d9850a847167
created: 2026-12-20
entry_kind: surface
log:
- '2026-12-20 current created codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-21 current confirmed codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
- '2026-12-30 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
reader: an agent that runs a bare codescout box
ships: all
status_since: 2026-12-30
---

**When:** a bare `codescout box` prints the root view (`root_head` in `src/cli/boxes/open.rs`): the first paragraph of the index, clipped at `INDEX_HEAD_BYTES` (600), the line `(the rest: .codescout/harness.md; sections: <the `## ` headings in file order>)` (`index_sections`, at most `INDEX_TOC_BYTES`, 180 bytes, the names that do not fit end the list as `+N`; with no heading the line is `(the rest: .codescout/harness.md)`), then the root ledger and one line per box. A missing index gives the line `The root index .codescout/harness.md is missing.`; with a root ledger there and outside a linked worktree the line ends with `; the next codescout box add or codescout box new makes it.` A missing root ledger gives `runtime: none; ` and the write that makes it (`first_write`, `src/cli/boxes/skeleton.rs`). The view itself makes neither. The whole view is bounded by `ROOT_VIEW_CAP` (4,000 bytes). The first box call of a session prints the card first ([[2026-12-13-an-agent-reads-the-box-core-card-on-its-first-box-call-and-a]]).
**Fed by:** `.codescout/harness.md`, the file of the repository, read by `first_paragraph` (headings skipped). A project that has none gets `src/cli/boxes/skeleton/root-index.md` with its first box write, a key-less `codescout box add` or a `codescout box new` (`make_index`, `src/cli/boxes/skeleton.rs`), so the paragraph exists in every project that has a box written by this version; the boxes' readmes feed the box lines.
**Holds / Must not hold:** the first paragraph holds that `codescout box` is the entry point and that `codescout box add` files in `runtime/runtime` (`the_first_paragraph_of_this_repositorys_harness_index_fits_the_root_view_whole`, `src/cli/boxes/open.rs`). It must not pass 600 bytes: a clipped teaching line is lost. The pointer line holds the names of the sections, so an agent reads one by name without a call for the heading map (`the_pointer_to_this_repositorys_harness_index_names_the_sections_agents_ask_for`). The rest of the file is read only when an agent opens it; its sections summarise the box rules and point to `docs/conventions/box-harness-reference.md`. No byte cap bounds it; `the_harness_names_every_core_verb_and_the_count` (`src/cli/boxes/core.rs`) pins its sections `The core verbs` and `Add a verb`, and `no_advertising_text_names_a_non_public_guide` (`src/prompts/mod.rs`) reads it as a prompt surface.

## Reaffirmed

2026-12-21: root_head now prints the section names on the pointer line (25d19e2d1); the entry text was updated in the same commit

2026-12-30: root_head and skeleton::make_index trigger updated for Option B (e2e6eb771): bare codescout box makes nothing; first key-less box add or box new makes the skeleton.
