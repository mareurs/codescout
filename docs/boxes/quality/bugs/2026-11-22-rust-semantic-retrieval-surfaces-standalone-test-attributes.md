---
kind: entry
status: fixed
title: Rust semantic retrieval surfaces standalone test attributes as entire chunks
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 investigating created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-26 investigating -> landed codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-11-28 landed -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
related:
- c157bac9ef052351
severity: medium
status_since: 2026-11-28
unverified: 'Minimal unrelated Rust repro now produces2standalone #[test] chunks among6stored chunks with source unchanged and owned cleanup. Current-main AST file is byte-identical to e6f07e9a6 by git diff, but current-main runtime and retrieval/repair effects remain untested.'
---

## Summary

On the projected Skim native cache, the query SkimItem trait text display preview output fuzzy matching returns three chunks whose entire content is a blank line plus #[test]. Repeating with detail_level:full returns those same complete chunks, so full formatting does not add a navigable declaration or behavior.

## Symptom (Effect)

Three returned source ranges: src/fuzzy_matcher/skim.rs888–889,956–957,977–978. Every content string is exactly newline plus four spaces plus #[test]. Full mode preserves those contents. The literal query pub trait SkimItem returns five related source chunks, including a complete DefaultSkimItem struct, but does not return the trait definition among those five. This is one query family, not proof that every query fails.

## Reproduction

Frozen native image338d956b... using binary cdc53728... (server commit e6f07e9a6), projected public source SHA87d685fd..., existing CodeRankEmbed index. Read native-projection-canaries-v1/semantic_search.json and native-semantic-full-canaries-v1/same-query-full.json under native-feedback-preparation-20261112/skim-rs__skim-1044. The same-query full probe uses the exact original query and limit3. Original and additional probes/cleanups remain intact.

## Environment

SQLite-vec, remote CodeRankEmbed768, CODESCOUT_DISABLE_SPARSE=1, private local embedding relay. Native project root/testbed, Rust/bash/markdown languages detected. Actual index verify reports130expected/stored files,5/5memories,no missing/orphan/nonvector chunks, Git current. This is the experiment's frozen runtime, not a claim about current main.

## Root cause

Measured2026-11-12: a read-only immutable SQLite scan reads all3738code_chunk rows. Exactly208have entire stripped content equal to #[test]. The three returned ranges store precisely the displayed attribute-only strings; this is not solely compact-preview truncation. The stored chunk covering the SkimItem declaration is lines45–49: a tail of doc-comment text plus the declaration. Why these boundaries are generated, and why the broad query ranks the attribute chunks highest, remain unknown.

## Evidence

The retained skim-stored-semantic-chunk-probe.log records the exact predicate/count, three stored rows and trait-declaration row. Its3738-row census agrees with the native workspace's3738chunks. Full query responses and tool schema are saved under native-projection-canaries-v1 and native-semantic-full-canaries-v1. Both native/embedding cleanups succeed; public source, static guidance and original template remain unchanged. Complete5999-byte source CLAUDE guidance is delivered through the native memory tool, and LSP returns real references/definition/call edge.

## Hypotheses tried

1. Compact preview alone removed useful code. Rejected for these three hits: detail_level:full is identical and SQLite stores the same strings.
2. Missing/stale source onboarding. Not supported by actual130/130file+5/5memory coverage, matching CodeRank env and source-backed LSP; index coverage does not establish retrieval relevance.
3. General embedding/ranking failure. Unproven: the literal query returns related implementation/struct chunks. Current main and other repositories remain untested.

## Fix

Unknown; do not change the frozen runtime or rewrite its cache while diagnosing. Inspect the frozen chunk-generation path and compare a precisely registered context/filter change offline before replacing any experimental tool version. Do not claim current main is affected without reproducing there.

## Tests added

Two actual query probes plus an independent readonly full-table census. No product regression or fix exists yet.

## Workarounds

Actual symbols, references, definition and LSP call graph remain usable. Preserve this as a retrieval-quality caveat; do not present a nonempty/index-complete result as proof of useful semantic context or infer low/recon repair quality from it.

## Minimal reproduction and source seam — 2026-11-12

A new unrelated Rust file with first_test,second_test and actual_implementation is indexed by the same frozen binary in an otherwise empty code store. Actual result:6stored chunks,2whose complete stripped content is #[test], public source unchanged, native/embedding cleanup complete. All inputs and rows are retained in minimal-rust-attribute-index-v2. V1 reached index success but its public-source guard caught native insertion of the private-memory ignore line(knownF-19); it remains an invalid fixture preparation, with the original Rust file unchanged. V2 predeclares that line before indexing and passes the guard. No Skim re-onboarding or cache replacement.

Source read after the repro: nodes_to_chunks emits any nonblank inter-declaration gap as a separate RawChunk with bare-file metadata. coalesce_small_chunks explicitly excludes gap chunks from its minimum-size merge. The AST chunker file has no diff between e6f07e9a6 and inspected mainHEAD53b3e9d75a2ffb0fae216cd95520733bb6a8a3d7. This localizes a relevant source seam; current-main runtime and ranking effects still need measurement. Archived issuec157bac9ef052351 is a related but fixed declaration-coalescing defect; it intentionally retained gaps and small isolated declarations, so do not reopen its old claim or infer all small chunks are defective. A proposed attribute/declaration association needs its own exact-range/metadata regression and relevance check.

## Same mechanism, closing braces: measured and fixed — 2026-11-26

**What.** The trailing-gap branch of `nodes_to_chunks` (src/embed/ast_chunker.rs) emits the closing line of every decomposed container as a chunk of its own, with the file path as its only metadata. `coalesce_small_chunks` skips gap chunks on purpose, so a lone `}` stays.

**Scale.** Project codescout, collection `code_chunks`: 140,438 chunks, 1,195 with no letter or digit (1,173 are `}`). Whole collection: 3,172 of 795,951 points (0.40%) in 23 projects. By language: kotlin 2,104, rust 400, typescript 388, markdown 187, python 63, java 17, javascript 13.

**Why it ranks.** A chunk is embedded as `ast_header + "\n" + content`, and the header of a gap is the file path. Recomputing that text on the embedder gave cosine 1.0 against the stored vector for 5 of 5 chunks of src/librarian/derived_vectors_qdrant.rs, a `}` chunk included; content alone gave 0.25 for the `}`. So the vector of a lone `}` stands for the file name. For "hybrid search combining dense vectors and sparse vectors in qdrant" its cosine was 0.596, against 0.371 for a normal chunk of the same file (one query). In three searches, 6 of 16 results were such chunks.

**Not the embedding backend.** The AMD embedder reproduced the stored vectors; none had NaN, all had norm 1.0.

**Fix.** `gap_has_meaning`: a gap becomes a chunk only if it holds a letter or digit. Commit cd383fe85 (experiments), patch-id 24d1efeb23dc09b926eef36ae2b7becc4df55616. Test `a_container_closing_brace_is_not_a_chunk_of_its_own` failed on HEAD with `RawChunk { content: "}", metadata: Some("src/s.rs") }` and passes now. Gate green: FMT, CLIPPY, LEAN and DEFAULT lanes exit 0, Python 2764 passed.

**What it does not fix.** A gap that holds a letter is kept, so this entry's `#[test]`-only chunks are not covered. HEAD has a `trailing_attribute_run` step for Rust attributes; I did not check whether it already removes them. This entry stays open for that case.

**Data.** After a rebuilt binary resynced project codescout, that file went from 34 chunks to 31, with no bare brace, and the punctuation-only points of the project went from 1,195 to 63. On 2026-11-26 the 2,985 punctuation-only points of the code languages were deleted from the other projects (792,967 points left). The 187 markdown points (`---` rules and similar) stay: a gap does not produce them. Sessions on an older binary can write the braces again.

**Still open.** Short chunks with a letter still embed with a file-path header, for example `use super::*;`, `impl QdrantDerivedStore {` and `svc.embedder.dimensions()`. Not measured.

## Resume

Fix landed in `0f824f852` (2026-11-26): `trailing_attribute_run` (`src/embed/ast_chunker.rs:634`) keeps a Rust outer attribute in the chunk of the declaration it decorates. Tests `rust_attribute_stays_with_the_declaration_it_decorates` and `rust_multiline_attribute_stays_with_the_declaration` pass: `scripts/with-slot.sh cargo test --lib --no-default-features ast_chunker` on HEAD 39018094c gave 76 passed, 0 failed. Not verified: a reindex of a real project. A pre-fix index of this repository (`.codescout/embeddings/codescout.db`, built 2026-09-14) holds 103 of 71980 chunks whose content is only `#[test]`, `#[tokio::test]` or `#[cfg(test)]`. Count the same after a reindex to close this entry. The ranking question (why the broad query ranks such chunks first) is not tested.

Original resume: locate the frozen e6f07e9a6 chunk-generation path; reproduce the attribute-only chunk creation on a minimal Rust file before changing a filter or policy. Keep complete probe evidence and distinguish stored chunk boundaries from ranking behavior and model outcomes.

## Closed

0f824f852 added trailing_attribute_run (src/embed/ast_chunker.rs:634, used at :719 for rust) so an outer attribute stays in the chunk of the declaration it decorates; cd383fe85 added gap_has_meaning (:668) to drop punctuation-only gap chunks. Tests pin both.
