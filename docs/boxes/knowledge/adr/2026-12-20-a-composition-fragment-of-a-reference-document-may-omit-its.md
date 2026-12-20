---
kind: entry
status: accepted
title: A composition fragment of a reference document may omit its Part of line
confidence: med
created: 2026-12-20
entry_kind: decision
log:
- '2026-12-20 accepted created codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
source: operator, 2026-12-20, review terminal; adopts proposal 2026-12-14-a-composition-fragment-of-a-reference-document-takes-no-part
status_since: 2026-12-20
---

**Decision:** A `fragment` entry of `context-engineering/composition` may omit `**Part of:**` when its segment sits in a prompt file that no model receives (a reference document: `src/prompts/guides/iron-laws-detail.md`, `librarian-runtime.md`, `scripting.md`). No graph code changes; the template readme of `context-composition` names `Part of` as optional for that case, and the three files then migrate like the others.

**Scope:** The 68 segments of those three files (37, 18 and 13 segment markers, counted 2026-12-20). Not the segments of a delivered surface: they keep `Part of`. Not `context-miner.md` and `write-answers.md`: other sessions own their fragments.

**Context:** Proposed 2026-12-14 by session 475155e2, after 191 of 266 segments moved into the box; adopted by the operator on 2026-12-20. Re-read 2026-12-20: the rule that only `**Provides:**` is optional now lives in the template, `.codescout/box/templates/context-composition/readme.md:45`, so a fragment without a surface still reads as a mistake. The three files have no delivery path: `get_guide` refuses them as `unknown topic` (`an_internal_topic_named_exactly_is_refused`, `src/tools/guide.rs:220`), and `src/prompts/mod.rs` reads them only in the test-side `segmented()` list and in `assembled!`. The graph does not need the edge: `check.py:63` prints a drifted fragment with no surface (`if surfaces else ""`), and `compose.py:89` orders providers by their `part_of` count without requiring one. The 3000-byte budget the proposal named was on the box readme, which is now 788 bytes; the template readme is 3346 bytes, with no budget found.

**Alternatives considered:** (a) A `context-map` surface entry "a model reads X" for each file: false, no model reads them. (b) Attach each fragment to the nearest delivered surface: it names a reader that does not exist, and a drift finding sends the re-reader to the wrong surface. (c) Leave the three files in source: 68 segments stay outside the box and the rule "prompt text lives in the box" has an unwritten exception. (d) Retire the three files and move their role into tests: larger, and the owner of `iron-laws-detail` must decide it.

**Consequences:** Easier: every segment can have its text in the box, and `compose` can still give the text of a feature. Harder: a reader can no longer take a missing `Part of` as a sign of an unfinished migration; the exemption can be tied to the three file paths rather than left to the author, which keeps that signal for every other file.

**Change scenarios absorbed:** A new reference document; a reference document that later gets a delivery path.

**Revisit-when:** A delivery path appears for one of the three files: add its surface entry and the `Part of` lines.

**Evidence:** `.codescout/box/templates/context-composition/readme.md:45` (the rule to amend), `docs/boxes/context-engineering/composition/scripts/check.py:63`, `docs/boxes/context-engineering/composition/scripts/compose.py:89`, `src/tools/guide.rs:220`. Not implemented yet: the readme sentence and the migration are the follow-up in `runtime/residuals` `2026-12-14-prompt-text-in-the-box-follow-ups-after-the-2026-12-14`.
