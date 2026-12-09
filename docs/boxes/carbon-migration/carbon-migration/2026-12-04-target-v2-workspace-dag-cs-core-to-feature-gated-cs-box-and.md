---
kind: entry
status: promoted
title: Target v2 workspace DAG (cs-core to feature-gated cs-box) and Box v2 Trait-Typed Relational Packages
closed: 2026-12-07
created: 2026-12-04
entry_kind: decision
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-07 open -> promoted codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-07
---

**What happened or what I chose:** Based on the cycle-cut audit of all 644 `.rs` files in `src/` and the census of `docs/boxes/` (7 boxes, 39 collections, 1,563 entries) + `.codescout/derived.db` (216.5 MB), we target a 5-crate acyclic workspace DAG (`cs-core` -> `cs-lsp`/`cs-index` -> `cs-mcp` with `--profile code-intel` + feature-gated `cs-box`) and Box v2:
- **Global `Kind Traits` + conflict-free canonical status classes:** Fix the 3 cross-collection status collisions (`blocked`, `landed`, `proposed`) and lift `decision`/`law`/`bug` traits out of collection silos (where 88.5% of `*-session-log` entries hold decision/lesson/bug content without `entry_kinds` support).
- **Self-similar Leaf vs. Composite Boxes:** Remove the 4 single-collection wrappers (`codescout/pika`, `codescout/hygiene`, `opencode/opencode`, `copilot-frictions/copilot`), support Composite Box templates + box-level "check.py" + `freeze`, and key collections as `(box, collection)` instead of `<box>-<collection>`.
- **Relational projections in `.codescout/derived.db`:** Project the `159` on-disk `anchors:`, collection status classes, normalized `areas`/`tags`, and `blocked_by` DAG edges plus secondary indexes (`document(key)`, `entry_doc(entry_kind)`), enabling `<5ms` `codescout box context <path|area>` and `codescout box ready`.

**Scope:** Covers the modularization target (`cs-core`, `cs-lsp`, `cs-index`, `cs-mcp`, `cs-box`) and the Box v2 schema/derived-DB evolution; does not authorize starting a rewrite before finishing E8-5/E8-6 and running Stage 4b.

**Unanchored:** Architectural direction entry recorded from `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` prior to crate extraction and schema migration implementation.

**Validation 2026-12-05 (second session):**
- `cs-core` as listed (`RecoverableError`, `detect_worktree_info`, `OutputBuffer`, `TelemetrySink`, markdown sections) holds unrelated concerns under one name: a utils crate. Name the domain concept of each part before extraction (errors, worktree detection, telemetry, markdown), or the crate becomes the place every module imports from.
- Box v2 adds new agent surfaces (repo-wide kind traits, reserved status names, composite box templates, `freeze`, `box context`, `box ready --claim`) and does not name which IRON LAW item each costs, as `CLAUDE.md` requires. The three status "collisions" are per-collection mappings, not shown defects. The `88.5%` buried-knowledge figure has no stated method; it counts words, not content.
- This collection's own key, `carbon-migration/carbon-migration`, has the single-collection wrapper shape that §5.1 of the review counts as a flaw.
- On hold: `box ready --claim`, composite templates and `freeze` wait until the read contract lands ([[2026-12-05-codescout-publishes-a-versioned-read-contract-for-box]]); the overseer is the first outside reader of box output.

**Why it matters later:** Extracting `cs-core` (`RecoverableError`, `detect_worktree_info`, `TelemetrySink`, markdown heading helpers) immediately makes `ast`, `symbol`, `retrieval`, and `lsp` acyclic, while splitting `src/memory/intent/` and non-box `src/cli/` into feature-gated `cs-box` removes `pulldown-cmark`, `ulid`, `jsonschema`, `serde_yml`, and ~75% of `git2`/`rusqlite` call sites from lean builds.

## Closed

**Promoted to:** [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]]
