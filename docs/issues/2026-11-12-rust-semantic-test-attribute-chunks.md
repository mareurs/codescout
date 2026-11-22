---
id: d25024261adb4d7c
kind: bug
status: investigating
title: Rust semantic retrieval surfaces standalone test attributes as entire chunks
tags:
- cluster/unclassified
- effort-steering
- retrieval
topic: effort-steering
opened: 2026-11-12
owner: marius
related:
- c157bac9ef052351
severity: medium
unverified: 'Minimal unrelated Rust repro now produces2standalone #[test] chunks among6stored chunks with source unchanged and owned cleanup. Current-main AST file is byte-identical to e6f07e9a6 by git diff, but current-main runtime and retrieval/repair effects remain untested.'
---

# BUG: Standalone Rust test attributes occupy complete semantic results

## Summary

On the projected Skim native cache, the query SkimItem trait text display preview output fuzzy matching returns three chunks whose entire content is a blank line plus #[test]. Repeating with detail_level:full returns those same complete chunks, so full formatting does not add a navigable declaration or behavior.

## Class fit

Unclassified retrieval/index-granularity issue: the code store includes standalone syntax decorations with no symbol or behavior context. This differs from missing vectors, stale Git state or failed source onboarding: file/vector/memory coverage is complete and actual LSP navigation works.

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

## Resume

Locate the frozen e6f07e9a6 chunk-generation path; reproduce the attribute-only chunk creation on a minimal Rust file before changing a filter or policy. Keep complete probe evidence and distinguish stored chunk boundaries from ranking behavior and model outcomes.
