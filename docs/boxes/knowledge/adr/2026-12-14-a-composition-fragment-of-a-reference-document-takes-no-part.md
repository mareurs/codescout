---
kind: entry
status: adopted
title: A composition fragment of a reference document takes no Part of line
closed: 2026-12-20
confidence: med
created: 2026-12-14
entry_kind: proposal
log:
- '2026-12-14 proposed created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-20 proposed -> adopted codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
status_since: 2026-12-20
---

**Decision:** A `fragment` entry of `context-engineering/composition` may omit `**Part of:**` when its segment sits in a prompt file that no model receives (a reference document: `iron-laws-detail.md`, `librarian-runtime.md`, `scripting.md`). No graph code changes; the readme names `Part of` as optional for that case, and the three files then migrate like the others.

**Scope:** The 68 segments of those three files. Not the segments of a delivered surface: they keep `Part of`. Not `context-miner.md` and `write-answers.md`: other sessions own their fragments.

**Context:** 2026-12-14, after 191 of 266 segments moved into the box. The readme says only `**Provides:**` is optional, so a fragment without a surface reads as a mistake. The three files have no surface: `src/prompts/README.md` calls them reference documents, `get_guide` refuses them as `unknown topic` (`an_internal_topic_named_exactly_is_refused`, `src/tools/guide.rs`), and only tests read them (`assembled!` in `src/prompts/mod.rs`, which also makes `iron-laws-detail` the owner of rules that other prompts restate). The graph does not need the edge: `check.py` prints a drifted fragment with no surface (`if surfaces else ""`), and `compose.py` orders providers by their `part_of` count without requiring one.

**Alternatives considered:** (a) A `context-map` surface entry "a model reads X" for each file: false, no model reads them. (b) Attach each fragment to the nearest delivered surface (`librarian-runtime` to the librarian one, because `librarian.md` links it): it names a reader that does not exist, and a drift finding sends the re-reader to the wrong surface. (c) Leave the three files in source: 68 segments stay outside the box and the rule "prompt text lives in the box" has an unwritten exception. (d) Retire the three files and move their role into tests: larger, and the owner of `iron-laws-detail` must decide it.

**Consequences:** Easier: every segment can have its text in the box, and `compose` can still give the text of a feature. Harder: the composition readme is 2996 of 3000 bytes, so the new sentence replaces another one; a reader can no longer take a missing `Part of` as a sign of an unfinished migration.

**Experiments:** None. The claim is read from the code.

**Decides when:** The owner of the composition box accepts or drops it. If accepted, the next change migrates the 68 segments with `scripts/prompt-text-to-box.py` and the data-file pattern of the earlier steps, and re-runs `composition check` and the dump.

**Change scenarios absorbed:** A new reference document; a reference document that later gets a delivery path.

**Revisit-when:** A delivery path appears for one of the three files: add its surface entry and the `Part of` lines.

**Adopted as:** [[2026-12-20-a-composition-fragment-of-a-reference-document-may-omit-its]], with one change: its evidence is re-read on 2026-12-20 (the rule now lives in the context-composition template readme, and the 3000-byte budget no longer applies).

**Evidence:** `docs/boxes/context-engineering/composition/scripts/check.py` (the drift finding), `docs/boxes/context-engineering/composition/scripts/compose.py` (`providers`), `src/prompts/README.md` ("reference documents"), `src/tools/guide.rs` (`an_internal_topic_named_exactly_is_refused`).

## Closed

Adopted by the operator on 2026-12-20 (review terminal) as the decision named in the Adopted-as line. Not implemented yet: the template readme sentence and the migration of the 68 segments are the follow-up in runtime/residuals 2026-12-14-prompt-text-in-the-box-follow-ups-after-the-2026-12-14.
