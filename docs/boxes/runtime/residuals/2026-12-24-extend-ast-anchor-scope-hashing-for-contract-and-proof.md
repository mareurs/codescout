---
kind: entry
status: open
title: Extend AST anchor_scope hashing for contract and proof scopes (Rattle requires/ensures readiness)
created: 2026-12-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-24 open created codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
source: docs/superpowers/specs/2026-12-24-knowledge-graph-design.md
status_since: 2026-12-24
---

**Goal:** Slice 1 shipped the `anchor_scope` schema (`full|signature|contract|proof`) and `#sym@<scope>` parser in `src/librarian/lifecycle/anchor/mod.rs` and `derived.db`. Extend tree-sitter extraction so `@contract` hashes only signature + `requires`/`ensures` clauses and `@proof` hashes only proof blocks, preventing proof-only churn from marking contract-anchored ADRs `SUSPECT`.

**Revisit when:** Rattle or another contract-annotated language enters active repos, or a real project hits `SUSPECT` noise from body/proof-only edits.
