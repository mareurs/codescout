---
kind: entry
status: open
title: 'Box v2 is deferred: kind traits, leaf and composite boxes, derived.db projections wait for the evals and an IRON LAW cost per surface'
created: 2026-12-07
direction: box
entry_kind: residual
log:
- '2026-12-07 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 edited:direction codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 edited:source codescout:75840d0b-294c-4395-8871-c0310db04460'
source: carbon-migration review 2026-12-07
status_since: 2026-12-07
---

**What is open:** Box v2, deferred. Three ideas from the 2026-12-04 architecture review (`docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md`, §5 and §7) wait for a decision:
- Kind traits and status classes shared across collections (lift `decision`, `law`, `bug` out of each collection's readme).
- Leaf and composite boxes: remove the single-collection wrappers (`codescout/pika`, `codescout/hygiene`, `opencode/opencode`, `copilot-frictions/copilot`, and `carbon-migration/carbon-migration` itself), composite box templates, box-level checks, `freeze`.
- Relational projections in `.codescout/derived.db` (anchors, status classes, areas and tags, `blocked_by` edges, secondary indexes) for a fast `codescout box context <path|area>` and `codescout box ready --claim`.

**Where it came from:** the carbon-migration decision "Target v2 workspace DAG (cs-core to feature-gated cs-box) and Box v2" (2026-12-04). Its other half was replaced: the `cs-core` crate by the leaf-module moves (done 2026-12-07; `error`, `markdown`, `symbol_model`, `progress`, `session_key` are leaves and no production module outside `tools` imports `crate::tools`), the 5-crate order by [[2026-12-05-v2-order-answer-the-product-question-with-a-code-intel]], and `cs-box` by [[2026-12-05-the-box-boundary-is-the-versioned-json-contract-not-a-crate]].

**What the 2026-12-05 validation found against it:** each idea adds an agent surface and names no IRON LAW item it costs, as `CLAUDE.md` requires. The three status "collisions" (`blocked`, `landed`, `proposed`) are per-collection mappings, not shown defects. The `88.5%` figure for decision content buried in session logs has no stated method; it counts words, not content.

**What would close it:** a proposal in `knowledge/adr` that takes one idea at a time, names the IRON LAW cost of each new surface, and reads every new surface through the versioned `--json` contract ([[2026-12-07-codescout-publishes-a-versioned-read-contract-for-box]]). Gate: after the Stage 4b eval and the outside-repository box run, because the second can show which box surfaces an outside user needs.

**Promoted from:** [[2026-12-04-target-v2-workspace-dag-cs-core-to-feature-gated-cs-box-and]]
