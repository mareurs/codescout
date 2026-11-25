---
kind: entry
status: accepted
title: The legibility scan measures only language-agnostic defects; name_collision is dropped
anchors:
- src/legibility/mod.rs#Defect sha256:1eeca5af8f2d6c2c6f85e24d24951dc6476cc19e8b04acd861e2247c04f921ed
- src/legibility/mod.rs#index_lane sha256:b4083afa3894b2dde65c549cb4c12692039516d2d827bf9aee89b976142e6cfc
- src/legibility/mod.rs#tests/index_lane_does_not_flag_name_collisions sha256:8f0d229fdc58fde67a6ebd0cf8c0ef11fe85914f86fe5d5912f381b15bcd7f24
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-25 accepted confirmed codescout:e92f6828-30de-424b-8042-683a37e13e68'
source: migrated from docs/adrs/2026-06-13-drop-name-collision-defect.md on 2026-11-23
status_since: 2026-11-25
---

**Decision:** The index lane of the legibility engine emits only defects that the tree-sitter AST measures the same way in every language, `over_budget_body` and `un_mappable_file`; the `name_collision` defect (one `name_path` that resolves to more than one symbol in a file) is removed.

**Scope:** The structural defects of the legibility scan (`src/legibility/mod.rs`), the entry gate of a refactor candidate. Not covered: the recorder lane, where the `ambiguous_name_path` friction family is still counted in `usage.db` and still adds to the score of a candidate that already has a structural defect, but cannot open a candidate by itself; and the symbol resolver, whose ambiguity error teaches the qualified form.

**Context:** Decided 2026-06-13. Dogfooding the engine on codescout gave a cluster of 19 `name_collision` rows (`LspClient/hover`, `SensitiveString/fmt`, `BookMetadata`), and two refactors moved trait impls into their own files to clear some. Three facts made the defect wrong. `edit_code` does not fail on such a collision: the qualified form `impl Trait for Type/method` resolves to one symbol, and only the hint of the ambiguity error misdirected (fixed in the same stream). The disambiguator is per language (the trait in Rust, the declaration kind in TypeScript, where declaration merging is idiomatic, the parameter types in Java and Kotlin), and the AST this scanner reads drops it. The language server disambiguates for free, but the batch scan avoids language servers on purpose, to stay fast and stateless. The other two defects need no language semantics.

**Alternatives considered:**
- Keep the disambiguator in the AST `name_path`. Lost: one parser change per language, awkward paths for Java signatures, and for TypeScript there is no defect to keep.
- Feed the detector the language-server view. Lost for now: cold start (kotlin 30-60 s) and state in a batch sweep defeat the reason the index lane exists.
- A heuristic that ranks "same name in different impl blocks" lower. Lost: it needs the same per-language structure the AST dropped.
- Keep it as a non-ranking nudge. Lost: the signal is wrong per language, and the hint already corrects the caller at the point of failure.

**Consequences:** Now easier: the engine is honest in every language by construction, since it measures bytes and lines only; no backlog row invites moving idiomatic code (trait impls, TypeScript namespace merges). Now harder: a bare ambiguous `name_path` has no backlog surface; the hint of the ambiguity error and the `ambiguous_name_path` analytics are what is left. The 19 rows closed because the detector was retired, not because the code changed.

**Change scenarios absorbed:** A newly indexed language inherits correct behaviour with no collision logic to write. A TypeScript file that merges declarations is never flagged.

**Revisit-when:** The legibility scan moves to an index lane backed by language servers, accepting their cost. Then per-language disambiguation is free, and a collision nudge that does not rank could come back.

**Evidence:** As of 2026-11-23:
- `src/legibility/mod.rs:10-19`: `enum Defect { OverBudgetBody, UnMappableFile }`, with the doc line that `NameCollision` was retired on 2026-06-13.
- `src/legibility/mod.rs:231-238` (`index_lane`): `over_budget_bodies` and `un_mappable_files` only.
- `src/legibility/mod.rs:242`: `CODE_FAMILIES` still lists `'ambiguous_name_path'` for the recorder lane's score; `score_and_rank` (`:290`) builds candidates from structural defects only.
- `src/legibility/mod.rs:494-515`: the guard test `index_lane_does_not_flag_name_collisions` (a `Debug` and a `Display` `fmt` on one type give zero defects).
- `src/symbol/query.rs:805`: `find_unique_symbol_by_name_path`, the resolver behind `edit_code`.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-25: The anchored code changed only in a comment or message that cites this decision: the citation moved from docs/trackers/ledgers/adr/ to docs/boxes/knowledge/adr/ in the box migration (a15dcd567). The decision holds.
