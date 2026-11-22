---
id: '6be8d6706de37d88'
kind: bug
status: mitigated
title: Member indexing uses a vector dimension incompatible with the root query context
tags:
- cluster/unclassified
- effort-steering
- embedding
- workspace
topic: effort-steering
closed: 2026-11-12
no_fix_commit: Experiment-local runtime/capture workaround only, source archived as WIP while publication is withheld; frozen product binary unchanged.
opened: 2026-11-12
owner: marius
severity: medium
unverified: Runtime-scoped workaround measured on one frozen-binary member; all configured member namespaces are running, final actor-context qualification and independent source review remain open.
---

# BUG: Fresh member index is incompatible with the root semantic query

## Summary

Root Arrow preparation explicitly configures CodeRankEmbed(768dimensions). CLI member indexing exits0 and adds1567chunks, but the subsequent actual semantic_search with project_id arrow-buffer returns structured ok:false: the selected store expects384dimensions while the root query supplies768. MCP isError is false and the status footer still says semantic search is ready. Thus an exit0 index/ready footer is not a working member retrieval proof.

## Class fit

Temporarily unclassified namespace/configuration coherence failure. A per-member collection's vector dimensions disagree with the root query's model. Unlike the known empty-member-scope bug9be2636148879f0f, the collection exists and a real scoped query fails with a concrete dimension error.

## Symptom (Effect)

The source-only member probe cannot qualify proper workspace retrieval. Separate source parity also fails because member CLI indexing writes arrow-buffer/.codescout metadata and a new arrow-buffer/.gitignore inside the writable source clone. No repair/model result is produced.

## Reproduction

Frozen CodeScout binary cdc53728d28a659b5a697048e6e5b719149693df2cf57cb8554ee0751ebf51bb. Common preparation v2 uses root CodeRank configuration and native shared CODESCOUT_SQLITE_DIR. Index /testbed then /testbed/arrow-buffer; query Rust Arrow immutable mutable buffers MutableBuffer with project_id arrow-buffer and limit3. Preserve the raw member-semantic.json instead of accepting MCP isError:false or exit0 as success.

## Environment

Scratch native-feedback-preparation-20261112/apache__arrow-rs-7783/common-preparation-v2/root-and-member-index-v1. Actual member CLI wall68.543s, exit0. Both owned native and embedding cleanups complete.

## Root cause

Actual arrow-buffer index-state names local:AllMiniLML6V2Q (384dimensions), while root queries use CodeRankEmbed(768). The member CLI loaded its local/default config independently of root configuration. Runtime-scoped CODESCOUT_EMBED_MODEL=CodeRankEmbed and CODESCOUT_EMBED_URL=http://source-embeddings:8000/v1 align both processes in a clean versioned cache; no machine-global file is changed.

## Evidence

Raw query says Expected384dimensions but received768. Actual all-path source comparison: only arrow-buffer/.codescout(index state/memories/private-memories/write lock) and arrow-buffer/.gitignore added, no existing public path changed or removed. Root data source remains immutable in its separate directory.

## Hypotheses tried

No model or paid call and no current-main binary replacement. Runtime-scoped model override and source-projection handling are under investigation. Root-only and first-member coverage are never relabeled as complete workspace readiness.

## Fix

Local experiment workaround: clean common-preparation-v3 reuses the single source-only onboarding/cache, declares25member ignore overlays before indexing, and binds model/URL per runtime. Four source-projection/environment tests pass; corrected canary succeeds. Frozen product binary remains unchanged. The all-configured-members-v1 qualification is running and no paid actor is admitted.

## Tests added

Four local workspace/context tests passed after observed3failures/1error: nested generated .codescout state excluded from public digest/native capture; declared source projection rejects nested .codescout; qualification Docker argv propagates the two explicitly bound runtime overrides. Actual corrected-first-member-v2 query returns3member-relative MutableBuffer hits, each checked against the real source line. Index state is CodeRankEmbed, public SHA13514f532d6dd7181b8919ed0e0773e133bd01b0ea06360d064bb4de5cb246b0 unchanged, native/embedding cleanup complete. This is one member proof, not all-member readiness.

## All configured namespaces — 2026-11-12

all-configured-members-v1 closes successfully for all25configured non-root projects. Each actual CLI index exits0, every saved index-state names CodeRankEmbed, and every actual project-scoped semantic call returns3hits checked against its member-relative source lines(75returned hits checked; not a corpus/relevance count). Public source SHA13514f532d6dd7181b8919ed0e0773e133bd01b0ea06360d064bb4de5cb246b0 stays unchanged throughout; owned native and embedding cleanups complete. No additional onboarding or client model call. Root617chunk-bearing files plus2independently measured empty README inputs remains literal native incomplete, a known separate verifier issuef4419d3fd1546572. LSP/actual first author request/final image and16slot qualification remain open.

## Workarounds

Keep paid admission closed. Preserve the partial member store as failure evidence; use a clean versioned cache for any corrected model dimensions instead of treating384and768vectors as interchangeable.

## Resume

Verify supported override on the frozen binary, keep source-only config identical across all arms, then recheck actual scoped results and source parity. Keep source and runtime costs distinct from efficacy.
