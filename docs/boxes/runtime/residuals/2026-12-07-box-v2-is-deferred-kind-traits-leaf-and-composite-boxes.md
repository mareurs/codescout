---
kind: entry
status: open
title: 'Box v2 is partly deferred: composite box templates, box-level checks, freeze and the remaining derived.db projections wait for the evals and an IRON LAW cost per surface'
created: 2026-12-07
direction: box
entry_kind: residual
log:
- '2026-12-07 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 edited:direction codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-07 edited:source codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-09 edited:title codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-28 edited:title codescout:166ef575-4f66-4ef1-8d6d-c21b4421788c'
source: carbon-migration review 2026-12-07
status_since: 2026-12-07
---

**What is open:** Box v2, partly built (2026-12-09). Two ideas from the 2026-12-04 architecture review (`docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md`, §5 and §7) wait for a decision:
- Built: the types `bug`, `task`, `decision` and `law` ship in the binary (Box v2 phase 1, 2026-12-09); phases 2-5 stay open in `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md`.
- Built: the single-collection wrappers are gone; the five default boxes each hold several collections (the default layout, 2026-12-09). Still open: composite box templates, box-level checks, `freeze`.
- Built (2026-12-24, the knowledge graph, `docs/superpowers/specs/2026-12-24-knowledge-graph-design.md`, started by the operator in session `agy:cb384926`): the `anchor` table and its indexes and the typed `blocks` / `depends_on` edges in `.codescout/derived.db`, `codescout box list --ready`, and the refusal to take an entry that another live session claims. The spec states the IRON LAW cost of its surfaces; it does not name this gate. Still open: status classes and areas in `derived.db`, and `codescout box context <path|area>`.

**Carve-out (2026-12-17):** the accepted ADR [[2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once]] overrides this gate, by operator choice, only for the partition of type and place (built as phase 1). The ideas that are still open above keep this gate. A keyword search of the operator's messages in sessions `75840d0b`, `97821387` and `22d18c64` found no ruling on them.

**Where it came from:** the carbon-migration decision "Target v2 workspace DAG (cs-core to feature-gated cs-box) and Box v2" (2026-12-04). Its other half was replaced: the `cs-core` crate by the leaf-module moves (done 2026-12-07; `error`, `markdown`, `symbol_model`, `progress`, `session_key` are leaves and no production module outside `tools` imports `crate::tools`), the 5-crate order by [[2026-12-05-v2-order-answer-the-product-question-with-a-code-intel]], and `cs-box` by [[2026-12-05-the-box-boundary-is-the-versioned-json-contract-not-a-crate]].

**What the 2026-12-05 validation found against it:** each idea adds an agent surface and names no IRON LAW item it costs, as `CLAUDE.md` requires. The three status "collisions" (`blocked`, `landed`, `proposed`) are per-collection mappings, not shown defects. The `88.5%` figure for decision content buried in session logs has no stated method; it counts words, not content.

**What would close it:** a proposal in `knowledge/adr` that takes one idea at a time, names the IRON LAW cost of each new surface, and reads every new surface through the versioned `--json` contract ([[2026-12-07-codescout-publishes-a-versioned-read-contract-for-box]]). Gate: after the Stage 4b eval and the outside-repository box run, because the second can show which box surfaces an outside user needs.

**Promoted from:** [[2026-12-04-target-v2-workspace-dag-cs-core-to-feature-gated-cs-box-and]]
