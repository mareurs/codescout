---
kind: entry
status: open
title: 'External consumer: move its 22 collections into the five default boxes, with the code and the cross-project convention changed in the same step'
created: 2026-12-11
entry_kind: idea
log:
- '2026-12-11 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
source: external consumer survey 2026-12-11, read-only; layout moves of recon/recon and of the shared summaries are done (external consumer main 817c8ad)
status_since: 2026-12-11
when: later
---

External consumer keeps 22 collections in its own boxes: `consumer` (7), `project-notes` (6), `raw` (5), `fury/measures`, `research/sources`, `runtime/runtime`, `codescout/hygiene`. `codescout box check` raises no layout note on them any more. The default layout of five boxes (`codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`) would still place most of them elsewhere. The move is not free, because consumer's code writes these addresses, also into other projects.

**What the code names (read 2026-12-11):**
- `src/deviations/rulings.ts:17`: `RULINGS = "knowledge/mining/rulings"`; it creates the collection in the repository of each project.
- `src/deviations/notes.ts:81`: `project-notes/<slug>-project`.
- `src/sources/projects.ts:36`: `docs/boxes/runtime/work-streams`, read from other projects.
- `src/board/eval.ts:53`: `docs/boxes/consumer/design/`.
- `src/agents.ts:87,92`: the prompt text names `project-notes/` and `consumer/from-project`.

**What a full move needs:**
1. An owner session. On 2026-12-11 no external consumer session owned the layout (`consumer-e2` said so).
2. A target map per collection, for example `consumer/design` to `knowledge/design`, `consumer/residuals` to `runtime/residuals`, `consumer/issues` to `quality/bugs`, `project-notes/*` and `raw/*` to a place that fits their filing rule. The `.gitignore` entries for `raw` and `project-notes` move with them.
3. One commit per move that changes the code constant, the tests and the prompt text together.
4. A convention for the other projects: the collections that external consumer created in them (`knowledge/mining/rulings`, `consumer/from-project`) need a rename or an alias, and a project that is not migrated keeps the old name.

**Cost if done badly:** a project that still has the old address silently loses its rulings, because the code would create a second, empty collection.

**Revisit when:** a supervisor session takes the layout, or `box mv` can leave an alias for the old address.
