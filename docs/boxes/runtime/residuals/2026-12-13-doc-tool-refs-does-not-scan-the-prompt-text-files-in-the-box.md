---
kind: entry
status: done
title: doc_tool_refs does not scan the prompt text files in the box until quickref-activate-home is reworded
closed: 2026-12-14
created: 2026-12-13
direction: box
entry_kind: residual
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 open -> done codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
source: prompt-text-in-the-box plan, Task 8 fix round 1 (Ruling F)
status_since: 2026-12-14
---

**What is open:** `present_tense_surfaces()` in `tests/doc_tool_refs.rs` does not walk `docs/boxes/context-engineering/composition/files`, so the dead-call and parameter scans do not read the 25 prompt texts that moved into the box. 9 of them, the segments of the three `src/prompts/guides/project-activation-bootstrap*.md` guides, were scanned before the move, because the scan walks `src/prompts/guides`; the other 16, from `src/prompts/source.md`, never were. With the box text folder walked, the only failure at this head is `foreign` (below), so the 9 are clean.

**Why:** the text file `docs/boxes/context-engineering/composition/files/2026-12-13-quickref-activate-home-return-to-the-home-project/quickref-activate-home.md` holds the line `- After workspace(activate, foreign) → activate home before turn end`. The parameter scan (`a_documented_tool_parameter_exists_on_that_tool`) reads the bare `foreign` as a parameter of `workspace`, which declares `action, language, name, path, post_compact`, and fails. The prompt-text move must stay byte-neutral, so the line was not changed there.

**What closes it:** a deliberate prompt-text change that rewords the line, for example `workspace(activate, <foreign>)` or `workspace(action="activate", path=<foreign>)`, and updates `tests/fixtures/prompt_surfaces/server_instructions.md`. Then re-add the `walk_md` line for `docs/boxes/context-engineering/composition/files` and a one-line assertion in `the_scan_is_not_reading_an_empty_corpus` that the scanned list holds a path under that folder.

## Closed

Closed by e9c3cc3c9: the line now reads `workspace(activate, <foreign>)`, the fixture is regenerated, present_tense_surfaces() walks docs/boxes/context-engineering/composition/files again, and the_scan_is_not_reading_an_empty_corpus pins that the walk reaches it.
