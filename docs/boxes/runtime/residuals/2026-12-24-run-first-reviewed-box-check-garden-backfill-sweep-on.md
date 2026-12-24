---
kind: entry
status: open
title: Run first reviewed box check --garden backfill sweep on codescout boxes after KG binary install
created: 2026-12-24
direction: box
entry_kind: residual
log:
- '2026-12-24 open created codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
source: docs/superpowers/specs/2026-12-24-knowledge-graph-design.md
status_since: 2026-12-24
---

**Goal:** Once `1a9bbd303` (plus the read-speed fix in `2026-12-24-knowledge-graph-merge-box-reads-are-2-to-60-times-slower`) is installed via `./scripts/rb.sh`, run `codescout box check --garden` on this repository and review/apply valid proposals (`typed_edge_upgrades`, `missing_anchors`, and `latent_conflicts` across ~1,063 live entries).

**Revisit when:** KG release binary is installed in `~/.cargo/bin/codescout`.
