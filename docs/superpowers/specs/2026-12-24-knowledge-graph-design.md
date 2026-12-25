# Knowledge Graph for Boxes, Trackers, Decisions, Conflicts & Code Anchors — Design

**Date:** 2026-12-24  
**Status:** Interview complete (14 decisions locked via `/grill-me`); ready for spec commit in a linked worktree.

---

## 1. Intent & Problem Statement

`codescout` already stores decisions, laws, memories, bugs, frictions, residuals, prompt fragments, and specs as committed Markdown files indexed into `.codescout/derived.db`. However, its relational intelligence is split across **three disconnected islands**:

1. **Body relation lines** ([relations.rs](../../../src/librarian/lifecycle/relations.rs#L108-L162)): `**<Label>:** [[key]]` paragraphs are stored in `derived.db`'s `edge` table, but *any* column-0 bold prose header containing a citation (such as `**Root cause:** ... [[key]]` or `**Fix wanted:** ... [[key]]`) is currently misparsed as a typed relation (`root_cause`, `fix_wanted`) and treated as a forward dependency by `cited_target_closed` ([checks.rs](../../../src/librarian/lifecycle/checks.rs#L140-L148)). Meanwhile, broken `**Rests on:**` targets are not flagged by `box check`.
2. **Frontmatter `type: ref` fields** ([refs.rs](../../../src/librarian/lifecycle/refs.rs#L1-L40)): validated on write and `check`, stored inside `entry_doc.fields_json`, and completely invisible to `derived.db`'s `edge` table and traversal tools.
3. **Code & segment anchors** ([anchored.rs](../../../src/librarian/lifecycle/anchored.rs#L56-L86) & [boxes.rs](../../../src/memory/intent/boxes.rs#L415-L465)): `anchors:` (`path`, `path#symbol`, `doc.md#heading`, `doc.md#@segment`) are NOT in `derived.db`. Overlap checks in `near_entries` scan only **one collection at a time**—leaving the 23 in-force decisions outside `knowledge/adr`, laws, memories, specs, and parallel sessions blind to each other—while `anchored.rs` drops `#symbol` / `#@segment` granularity down to whole files.

As a result:
- **Decision conflict detection is manual and brittle** ([CLAUDE.md](../../../CLAUDE.md#L56-L58) warns agents that root `box find` can hide ADRs and relies on prompt adherence to search `knowledge/adr` and spawn Opus).
- **Drift (`SUSPECT`) stops at 1 hop** ([mod.rs](../../../src/librarian/lifecycle/timeline/mod.rs#L95-L110)) and never reaches specs or tasks; `proposed` decisions already count as `in_force`.
- **Trackers lack a dependency execution DAG**: [ranking.rs](../../../src/librarian/lifecycle/ranking.rs#L80-L110) sorts only by fields and dates with no unblocked `ready` frontier or downstream fanout priority.
- **Parallel agents across linked worktrees and sessions** have no fast shared view of peer `scratch` plans, `taken` claims, unmerged decisions, or active symbol edits.

---

## 2. SOTA Landscape & Architectural Positioning (2025–2026)

| Paradigm / System | Core SOTA Mechanism | What `codescout` Adopts vs. Rejects |
|---|---|---|
| **Markdown + Wikilink KGs** (*Karpathy LLM Wiki, Basic Memory, Obsidian-MCP*) | Plain `.md` files + `[[wikilinks]]` + typed relation lines as sole Git-diffable store; disposable SQLite graph index; `wiki_lint` for orphans, cycles, and broken links. | **Adopt in full.** Keeps committed Markdown as sole durable store ([2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md](../../../docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md)); rejects opaque external graph DBs (Neo4j/FalkorDB/Cognee) and LLM-hallucinated sub-document concept nodes. |
| **Agent Work DAGs** (*Steve Yegge's `Beads` / `bd`, Linear MCP*) | Git-native task graph with `blocks` / `depends-on` / `discovered-from` / `duplicates` / `supersedes`, 1-call `ready` frontier (zero open blockers), and atomic `--claim` across worktrees. | **Adopt** derived `--ready` frontier, transitive unblock fanout ranking, satisfied-vs-abandoned blocker checks, and cross-worktree double-`take` prevention—without introducing a second `.beads/` JSONL store. |
| **Bi-Temporal Agent KGs** (*Zep / Graphiti*) | Separates valid-time (`in_force` window) from transaction-time (`created`/`log`), resolving contradictions via non-destructive supersession/invalidation chains rather than RAG append or destructive overwrite. | **Adopt** clean `proposed` vs. `in_force` separation, edge-based `conflicts_with` lifecycle, `decisions --at`, and transitive derived `SUSPECT` invalidation without mutating downstream files on disk. |
| **Associative & Self-Linking Memory** (*A-MEM, HippoRAG 2*) | Hybrid BM25 + vector + 1–2 hop graph neighborhood reranking on read; candidate neighbor synthesis on write. | **Adopt** local `sqlite-vec` + BM25 + 1-hop graph reranking in `box find` and local write-time candidate hints; **reject** autonomous background LLM writes in favor of propose-only `tracker-hygiene` / `context-miner` gardening. |
| **Code ↔ Decision Context Graphs** (*Maker-Checker ADR compliance, Factory / Augment*) | Bipartite graph linking decisions/contracts/tasks to exact code symbols and seams; pre-execution write-set collision checks across parallel agents. | **Adopt** first-class `anchor` nodes (`path#symbol` -> `path` rollup) in `derived.db` plus an incremental `<resident>/<repo>/overlay.db` for live multi-session/worktree collision checks. |
| **Small Trusted Checkers & Closed-World Shapes** (*Anthropic's Rattle `.rt`/`.antt`, SHACL vs. OWL, Cedar/Lean, `datafrog`/`crepe` Stratified Datalog*) | Rattle pairs AI-authored `.antt` specs/proofs (`requires`/`ensures`) with a small deterministic Rust checker emitting structured "open-goal" witnesses; closed-world SHACL + stratified Datalog catch missing edges and recursive contradictions where Open-World OWL fails. | **Adopt** closed-world YAML relation shapes (`min`/`max`/target types/statuses) + an in-memory Rust stratified Datalog pass (`crepe`/`datafrog`) emitting Rattle-style failure witnesses, and reserve `anchor_scope` (`full\|signature\|contract\|proof`) + `verified_by` in Slice 1 (deferring `.rt`/`.antt` parser/LSP integration until a target repo uses Rattle). **Reject** Open-World OWL reasoners and RDF/SPARQL stacks. |

---

## 3. IRON LAW Cost & Benefit Accounting

Per [CLAUDE.md](../../../CLAUDE.md#L7-L19) and [what-codescout-owes-an-agent.md](../../../docs/conventions/what-codescout-owes-an-agent.md):

- **Costs:**
  - **IRON LAW A (Simplicity):** Adds **one** core box verb (`graph`, moving core verbs from 15 → 16) and structural `--rel` / `--unrel` flags on `add` / `edit`, plus `--ready` on `list` and `--judged` on `decisions`. In exchange, retires the 3 collection-local Python scripts (`graph.py`, `neighbors.py`, `path.py`) in `context-engineering/composition` and unifies 3 disconnected link/anchor scanners (`anchored.rs`, `timeline/load.rs`, `refs.rs`) onto `derived.db`.
  - **IRON LAW D (Token economy):** `show` adds a compact 1-hop edge block (omitted when empty); `add`/`edit` prints candidate conflicts/links only when above threshold; `path_delivery` stays frozen during the active S2 experiment and is subsequently capped at `<= 2,048 B` avg.
- **Buys:**
  - **IRON LAW B & C (Natural / Known patterns):** `box graph <key>`, `box list --ready`, and `add --blocks <key>` match standard CLI/DAG idioms (`bd`, `git`, Markdown wikilinks).
  - **IRON LAW E (Few turns):** Status + relation mutations happen in **1 `edit` call** instead of 2 separate frontmatter + `--old`/`--new` calls; `show`, `find`, and `path_delivery` surface upstream ADRs and conflicts without extra discovery turns.

---

## 4. Architecture Overview & Dual-Layer Storage

```mermaid
flowchart TD
    subgraph Git["Committed Checkout & Worktree Markdown (Sole Durable Store)"]
        Entries["Box Entries (decisions, laws, memories, bugs, tasks, fragments)"]
        Docs["Specs, Plans, Conventions & CLAUDE.md (@segments)"]
        Readmes["Box & Collection readme.md (TypeDef + box-to-box edges)"]
    end

    subgraph Derived["Per-Checkout .codescout/derived.db (Deterministic Graph)"]
        DocTbl["document + entry_doc"]
        EdgeTbl["edge (canonical rel + inverse view + type:ref)"]
        AnchorTbl["anchor_node + anchor_edge (path#symbol -> path rollup)"]
        VecTbl["sqlite-vec + BM25 chunks"]
    end

    subgraph Resident["Repo-Wide <resident>/<repo>/overlay.db (Liveness-Filtered Ephemeral Layer)"]
        Scratch["Live scratch --kind plan (--anchor / --rel)"]
        SiblingWT["Sibling worktree taken tasks & unmerged decisions"]
        Observed["Observed live peer file/symbol edits"]
    end

    Entries --> Derived
    Docs --> Derived
    Readmes --> Derived
    Scratch --> Resident
    SiblingWT --> Resident
    Observed --> Resident

    Derived --> Engine["Rust Stratified Datalog Checker (crepe / datafrog): Shapes, Conflicts, SUSPECT & --ready"]
    Resident --> Engine
    Foreign["Sibling Repo derived.db (foreign.rs immutable=1)"] -.-> Engine
```

### 4.1 Node Universe

1. **Markdown Artifact Nodes (`derived.db`):**
   - All box entries (`docs/boxes/<box>/<collection>/<entry>.md`), specs/plans (`docs/superpowers/**`), conventions, `CLAUDE.md`, and box/collection `readme.md` files (enabling horizon [`2026-11-18-box-to-box-edges`](../../../docs/boxes/knowledge/horizon/2026-11-18-box-to-box-edges-are-relation-lines-in-the-readme.md)).
2. **Code & Document Anchor Target Nodes (`derived.db`):**
   - First-class normalized target nodes for `path`, `path#symbol`, `doc.md#heading`, and `doc.md#@segment`, with an explicit containment rollup edge (`path#symbol --in_file--> path`).
   - Replaces the file-only in-memory scanner in [anchored.rs](../../../src/librarian/lifecycle/anchored.rs#L56-L78) and allows symbol-precise overlap queries (`anchors_overlap`: exact fragment match OR either side anchors the whole file).
3. **Foreign Repo Leaf Nodes ([foreign.rs](../../../src/librarian/derived/foreign.rs#L60-L98)):**
   - Cross-repo `[[other-repo/key]]` citations stay external leaf references resolved read-only (`immutable=1`) when present locally.
4. **Live Multi-Session & Worktree Overlay (`<resident>/<repo>/overlay.db`):**
   - Keeps `.codescout/derived.db` 100% git-tree/worktree deterministic while maintaining a lightweight repo-wide SQLite table in `<resident>/<repo>/overlay.db`, filtered strictly by session `Liveness` ([scratch.rs](../../../src/cli/boxes/scratch.rs#L21-L25)).
   - Updated **incrementally on writes** (zero cross-worktree `git status` scans on read) from three sources:
     1. `codescout box scratch add --kind plan [--anchor TARGET]... [--rel R=K]...`
     2. Unmerged sibling-worktree `taken` claims and `proposed`/`accepted` decisions written through `codescout box`
     3. Observed file/symbol edits by live peer sessions (`edit_code`, `edit_file`, `box at --kind write`)

> [!IMPORTANT]
> No free-floating LLM-extracted entity/concept nodes are materialized in `derived.db`. Every durable node corresponds to an addressable Markdown file or an addressable file/symbol/segment anchor target.

### 4.2 `derived.db` Schema Additions (Bump `SCHEMA_VERSION`)

`derived.db` drops and rebuilds automatically on `SCHEMA_VERSION` upgrades ([schema.rs](../../../src/librarian/derived/schema.rs#L252-L266)):

- **`edge` table enhancements:**
  - `origin TEXT NOT NULL` (`'body_rel' | 'prose_cite' | 'frontmatter_ref'`) — projects both body `**<Label>:** [[key]]` lines and frontmatter `type: ref` fields (`refs.rs`) into one unified edge index.
  - `canonical_rel TEXT` — normalized forward relation name (NULL for untyped `prose_cite`), paired with an index on `(dst_key, canonical_rel)` so incoming/inverse walks are O(1) index lookups without editing both files on disk.
- **`anchor` table (new):**
  - `(src_rel_path TEXT, ord INT, target_path TEXT, target_fragment TEXT, kind TEXT, anchor_scope TEXT NOT NULL DEFAULT 'full', recorded_sha256 TEXT, PRIMARY KEY (src_rel_path, ord))` plus indexes on `(target_path, target_fragment)` and `(target_path)`.
  - `anchor_scope` reserves `'full' | 'signature' | 'contract' | 'proof'` from day one (`'full'` today; `'signature'` for Rust/TS/Python function signatures, and `'contract'` / `'proof'` for verified contract languages like Rattle `requires`/`ensures` + `.antt` proofs or Verus/Kani, preventing internal body refactors from triggering false `SUSPECT` drift when the contract holds).

---

## 5. Edge Representation, Ontology & Prose De-Contamination

### 5.1 One Authoring Model + One-Call Structural Mutation

- **In Markdown:** Typed document-to-document edges live canonically as column-0 body relation paragraphs (`**<Canonical Label>:** [[key]]`), preserving human/Obsidian readability and existing corpus compatibility. Frontmatter `type: ref` (used in external repos like `extended-crawler`) and `anchors:` remain valid and project into the same `derived.db` graph.
- **On CLI & JSON (`add` and `edit`):**
  - Add structural flags `--rel <rel>=<key>` (repeatable), `--unrel <rel>=<key>` (on `edit`), plus ergonomic shorthands for core relations (`--depends-on`, `--blocks`, `--rests-on`, `--conflicts-with`, `--implements`, `--part-of`, `--relates-to`, `--duplicates`).
  - Lift the current `edit` split (`"a body change and a frontmatter change are two calls"`) for structural relation mutations: `codescout box <box> edit <entry> --status taken --depends-on <other>` updates frontmatter and structurally inserts/removes the canonical `**<Label>:** [[key]]` line in **one atomic write**, validating target existence and allowed types/statuses immediately.

### 5.2 Core Relation Ontology & Inverse Normalization

Only declared relation labels (core ontology + `TypeDef` / collection `readme.md` `relations:` extensions) produce typed `canonical_rel` edges. **Any `[[key]]` inside an unrecognized bold prose paragraph (e.g., `**Root cause:**`, `**Evidence:**`, `**Fix wanted:**`) falls back cleanly to an untyped prose citation (`cites`)** instead of polluting the graph or triggering false `cited_target_closed` findings. Passing an unknown `--rel` flag on CLI/JSON normalizes known aliases (printing one `"understood ..."` line per IRON LAW F) or refuses typos with the valid relation list.

| Canonical `rel` | Accepted Inverse / Aliases (Normalized in `derived.db`) | Operational Semantics in Rust |
|---|---|---|
| `depends_on` | Inverse of `blocks`; aliases `blocked_by`, `waits_on` | **Work DAG blocker:** source is off `--ready` until target reaches a satisfying status (`done`/`fixed`/`accepted`/`adopted`); `dropped`/`wontfix` target flags `dependency_abandoned`. Acyclic (`check` flags cycles). |
| `rests_on` | Inverse of `supports`; alias `assumes` | **Normative / evidential foundation:** transitive `SUSPECT` propagates from target to source if target drifts, ends in an invalidating status (`superseded`, `dropped`, `promoted`, or an unsatisfying/untyped closure), or enters conflict. Satisfying completion statuses (`adopted`, `done`, `fixed`, `accepted`, `shipped`, etc.) mean the foundation was built/fulfilled and do **not** end what rests on it. Acyclic. |
| `supersedes` | Inverse of `superseded_by` | **Full temporal replacement:** managed atomically by `supersede`; backward provenance (exempt from `cited_target_closed`). `drift.stale_supersession_cite` fires only when the target itself has status `superseded` and a live in-force successor head exists. `Replaces` is intentionally **not** an alias (prose `**Replaces:** use 1 of [[x]]` stays an untyped `prose_cite`); partial replacements use prose + `relates_to` or a collection-declared `relations: amends` shape. |
| `conflicts_with` | Symmetric; alias `contradicts`, `excludes` | **Incompatibility:** allowed cleanly when one side is `proposed` (pending ruling); flags an active conflict finding in `check` / `decisions` / `at` if both sides are `in_force`. |
| `implements` | Inverse of `implemented_by` | **Spec/ADR -> Task/Code link:** propagates upstream ADR/spec `SUSPECT` drift to open implementation tasks and specs. |
| `verified_by` | Inverse of `verifies`; alias `proved_by` | **Verification & proof link:** connects an ADR, law, or spec to `quality/probes` mutation probes and tests today, and to machine-checked formal proofs (Rattle `.antt`, Verus, Creusot, Kani) tomorrow. |
| `part_of` | Inverse of `contains`; alias `parent`, `epic` | **Hierarchy:** rolls subtasks/fragments up to a work-stream, epic, or prompt surface. Acyclic. |
| `promoted_from` | Inverse of `promoted_to` | **Lifecycle provenance:** staging -> ledger lineage (backward provenance). |
| `discovered_from` | Alias `grown_from`, `caused_by` | **Origin provenance:** bug/task discovered while working another entry (backward provenance). |
| `duplicates` | Symmetric | **Deduplication:** links duplicate bugs/frictions (`close <dup> superseded --duplicates <canonical>`). |
| `relates_to` | Symmetric; alias `related`, `see_also` | **Associative link:** 1-hop context & retrieval boost without blocking or `SUSPECT` cascade. |
| *Type/Readme Extensions* | e.g. `provides`, `requires` in `composition`; `type: ref` fields | Validated per `TypeDef` / `readme.md` closed-world shape rules (§ 5.3) and [refs.rs](../../../src/librarian/lifecycle/refs.rs#L55-L95). |

### 5.3 Closed-World Shape Rules, Stratified Datalog Kernel & Failure Witnesses

1. **Why Closed-World Shapes + Stratified Datalog (Not OWL or Raw SQLite CTEs):**
   - **OWL's Open-World Trap:** Under OWL's Open-World Assumption and lack of Unique Name Assumption, a missing required link (`min: 1`) raises no error (it assumes an unseen node exists), and conflicting single-valued edges get inferred as `owl:sameAs`. Software trackers and ADRs require **Closed-World Validation** over the committed snapshot.
   - **SQLite `WITH RECURSIVE` Limit:** Multi-hop contradiction rules require **negation over transitive closures** (e.g., *"live spec Z transitively `rests_on` Y, Y is `superseded_by` X, and Z does NOT `rest_on` X"*, or `--ready` excluding transitive cycles/unsatisfied blockers), where SQLite recursive CTEs forbid or poorly optimize negated recursion.
   - **Tiny Trusted Rust Fixpoint Kernel:** Keep SQLite (`derived.db`) strictly as the tuple store, and hydrate `(document, edge, anchor)` triples into an embedded zero-LLM Rust stratified Datalog kernel (**`crepe`** or `rustc`/Polonius's **`datafrog`**, running in **<1–5 ms** for thousands of entries):
     - *Stratum 1 (Positive Fixpoints):* transitive `rests_on`, `depends_on`, `part_of`, `supersedes`, and `anchor` symbol→file rollups.
     - *Stratum 2 (Closed-World Negation & Violation Predicates):* shape cardinality/type/status breaches, `relation_cycle`, `active_conflict`, transitive `SUSPECT`, `dependency_abandoned`, `stale_supersession_cite`, and the `--ready` frontier.
2. **Closed-World YAML Shape Rules (SHACL-Lite on `TypeDef` / `readme.md`):**
   Start simple—no RDF/SPARQL syntax—mirroring the existing `files:` status-gated contract:
   ```yaml
   relations:
     provides:
       to_types: [fragment, feature]   # or to_collections: [incidents]
       to_status: [current, open]      # optional allowed target statuses
       min: 1                          # closed-world minCount (0 by default)
       max: null                       # closed-world maxCount (null = unbounded)
       when_status: [current, in-force] # optional; allows draft filing before required links exist
   ```
   This directly expresses rules like *"a review must link a person to an incident"* or replaces custom Python shape checks like `composition/scripts/check.py` ("a live fragment must `provide` >= 1 live feature") declaratively in Rust.
3. **Rattle-Style Structured Failure Witnesses ("Open Goals"):**
   Inspired by Rattle's `.dev` open-goal diagnostics and `what-codescout-owes-an-agent.md` (*"A refusal does the job or hands over the exact next call"*), every shape refusal or `box check` finding emits a minimal deterministic **witness**:
   - `rule`: canonical rule ID (e.g. `shape.min_count`, `dag.cycle`, `conflict.anchor_clash`, `drift.transitive_suspect`)
   - `subject` & `witness_path`: exact offending entry keys / multi-hop edge trace
   - `expected` & `remedy`: allowed target types/statuses and the exact 1-line `codescout box ...` command to discharge it.
4. **Frontend Parser TCB Guard & Future Rattle (`.rt` / `.antt`) Readiness:**
   - Rattle's Dec 2026 post-mortem (`HN #50958822`, 3 frontend parser bugs) reinforces [parsers-over-a-namespace.md](../../../docs/conventions/parsers-over-a-namespace.md): the Markdown/frontmatter/relation parser feeding the Datalog checker must be lossless and fuzz/mutation-tested (`quality/probes`) so malformed or prose lines never silently masquerade as or drop real edges.
   - **Future Rattle Language Hook (Deferred until needed):** Because Rattle (`github.com/anthropics/rattle`) ships Tree-sitter grammars (`editors/tree-sitter/`) and a stdio Rust LSP (`crates/antt-lsp`), future support plugs cleanly into [mod.rs](../../../src/ast/mod.rs#L71-L122) (`detect_language` for `.rt` and `.antt`, grouped into one `"rattle"` `language_family` for seamless `src/*.rt` ↔ `specs/*.antt` ↔ `proofs/Invariants.antt` navigation) and connects directly to `anchor_scope = 'contract' | 'proof'` + `verified_by` edges with no KG schema migration.

---

## 6. Normative Governance: Conflict Detection, Standing & Transitive `SUSPECT`

### 6.1 Normative Scope & `READ_SCHEMA_VERSION = 2`

- **All `judged` entry types** (`decision`, `law`, `gotcha`, `memory`, `reference`, `surface`, `fragment`) participate in `decisions --judged`, soft `possible_conflicts`/`candidate_links` warnings, and transitive `SUSPECT` propagation.
- **Normative hard-gate scope:** The Exit 2 anchor-clash hard gate (§ 6.2.1) applies strictly to mutually exclusive normative rule kinds (`decision`, `law`, `gotcha`), so descriptive whole-file summaries (`memories/core`, `knowledge/reference`, `context-map` surfaces, `composition` fragments) never falsely hard-block ADRs or `reaffirm` calls.
- **`proposed` != `in_force`:** In [mod.rs](../../../src/librarian/lifecycle/timeline/mod.rs#L45-L53), `proposed` is separated from `in_force`. A `proposed` decision is a candidate awaiting operator/Opus resolution and does not govern code until `accept`ed.
- **External Read Contract ([timeline.rs](../../../src/cli/boxes/timeline.rs#L42-L48)):** `box decisions` stays focused on `type = decision` by default (adding `--judged` to include `law` and `memory`), separates `proposed` entries from `in_force`, adds `conflicts` and `scope` (`ledger` vs. box-local `staging`), and bumps `READ_SCHEMA_VERSION` from `1` → `2` with coordinated contract tests for `consumer.db`.

### 6.2 Two-Tier Conflict Discovery & Resolution Workflow

1. **Deterministic Hard Gate (Cross-Box & Cross-Worktree):**
   - On `add` / `edit` / `reaffirm` of any normative rule entry (`decision`, `law`, `gotcha`): check anchor overlap (`path#symbol` / `path`) across **every** live in-force normative rule in `derived.db` + `overlay.db` (not just the target collection). Refuse (`exit 2`) unless the caller passes:
     - `supersede <old>` (replacing it),
     - `--status proposed --conflicts-with <old>` (filing an explicit conflict/Opus proposal without disturbing the in-force rule), or
     - `{"distinct_from": ["<old>"]}` (confirming orthogonal rules on the same file/symbol, recorded as `relates_to` / `distinct_from` metadata).
   - On `take` of a `task` or `bug`: refuse (`exit 2`) if `overlay.db` or `derived.db` shows the entry is already `taken` by another live session/worktree (unless `--force` reclaims it).
2. **Probabilistic & Session Soft Shortlist (Zero External LLM Cost):**
   - Every `add` / `edit` runs a local hybrid query (`sqlite-vec` cosine similarity + BM25 + 1-hop shared neighbors + `overlay.db` live `scratch` plan / observed-edit overlaps) across all boxes and prints up to 5 high-scoring candidates (`possible_conflicts:` / `peer_activity:` / `candidate_links:`).
3. **Opus Adjudication & Persistent Conflict Lifecycle ([CLAUDE.md](../../../CLAUDE.md#L56-L58)):**
   - When an agent hits a normative conflict, it dispatches the Opus conflict-proposer subagent and records the proposal either by superseding/amending (after user approval) or by persisting `--status proposed --conflicts-with <adr-key>` so the conflict survives session compaction and surfaces in `box decisions`, `box check`, and `show` until resolved (`accept`/`supersede`, `edit`+`reaffirm`, or `drop`).
   - If two *already `in_force`* entries carry `conflicts_with`, `box check` exits 1 (`active_conflict`) and `decisions` marks both `CONFLICT`.

### 6.3 Cycle-Safe Transitive `SUSPECT` Propagation

- Extend [mod.rs](../../../src/librarian/lifecycle/timeline/mod.rs#L95-L110) from 1-hop `decision -> decision` to a **cycle-safe BFS over `derived.db`** along `rests_on` and `implements` into all downstream decisions, laws, memories, specs, and open tasks.
- Downstream files on disk are **never mutated**; `SUSPECT` reasons report the shortest provenance chain (e.g., `SUSPECT: rests on [[adr-a]] -> anchor src/server.rs#init changed`).
- An upstream ending (`superseded`, `dropped`, `promoted`, closed) is a cause only when it is later than the last `reaffirm` of every entry on the chain, the judged one included. A creation or a status change does not count: whoever writes a decision on a plan need not know that the plan lost its foundation. So `reaffirm` of the judged entry clears it even when no verb reaffirms the entry between (a `design`). A cause with no date (a changed anchor, a citation that does not resolve) is cleared only at its own document.

---

## 7. Work Execution DAG (`--ready` Frontier & Fanout Ranking)

- **Derived Readiness (Zero Disk Cascade):**
  - `codescout box [<key>] list --ready` returns actionable `open` items (excluding `taken` items in `derived.db` or live `overlay.db`, and excluding manually `blocked` items waiting on external `revisit_when` / `revisit_by` events) whose `depends_on` (and inverse `blocks`) targets have **all** reached a *satisfying* status (`done`, `fixed`, `mitigated`, `accepted`, `adopted`, `in-force`).
  - Manual `status: blocked` (`revisit_when` / `revisit_by`) is reserved strictly for **external non-graph waits** (e.g., operator ruling, hardware host, calendar window).
- **Abandoned Blocker Detection:**
  - If an open item `depends_on` a target that closed in an *unsatisfying* status (`dropped`, `wontfix`), the item does **not** enter `--ready`; `box check` and `show` flag `dependency_abandoned` so an agent or human explicitly re-plans or drops it.
- **Critical-Path Fanout Ranking:**
  - Extend [ranking.rs](../../../src/librarian/lifecycle/ranking.rs#L80-L110) so ready items receive a topological priority term based on **transitive downstream unblock count** (how many open tasks/bugs transitively wait on this item) alongside `severity` and `revisit_by`.

---

## 8. Agent Surface, Graph Hygiene & Active S2 Guardrail

### 8.1 Push-by-Default + One New Core Verb (`graph`)

1. **`codescout box [<key>] graph [<entry>] [--in|--out|--both] [--rel R]... [--depth 1..5] [--to <dst>] [--json]`:**
   - **One Rust core verb** replacing `composition`'s 3 Python scripts (`graph.py`, `neighbors.py`, `path.py`; `compose.py` stays collection-owned in `composition`).
   - With no `<entry>`: prints the collection's edge summary and hub/conflict counts. With `<entry>`: BFS neighborhood walk (`--both` default, `--depth 1` default). With `<entry> --to <dst>`: bidirectional shortest path. Every negative result names the start key, direction, relation filter, and depth examined.
2. **Enriched Default Reads (`show`, `find`, `check`):**
   - `show <entry>`: appends a compact 1-hop `Edges:` block (incoming & outgoing typed relations, blocker status, conflict/suspect chain, and live `overlay.db` peer activity if any).
   - `find <query>`: combines lexical match + local `sqlite-vec` + 1-hop graph authority/type weight (in-force ADRs and laws boosted so root `box find` no longer hides ADRs).
   - `check`: adds deterministic graph linting—broken relation targets (closing the open `Rests on` friction), `depends_on`/`rests_on`/`part_of` cycles, `active_conflict`, and `dependency_abandoned`.

> [!WARNING]
> **Active S2 Pre-Registration Guardrail ([2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit.md](../../../docs/boxes/knowledge/adr/2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit.md)):**  
> S2 is currently in a live blind-ruled measurement window until `(e)` reaches `150/150` combinations (~`2027-01-10`), with a `2,048 B` average delivery cap (currently `1,727 B`, `68.5%` from `docs/superpowers/{specs,plans}`).  
> **Rule:** Do **not** alter the live `anchored-entries` emitter (`src/engines/emitters.rs` / `box at`) until S2 reaches `150/150` or the operator closes S2. When `path_delivery` KG enrichment activates post-S2, enforce a hard `<= 2,048 B` priority budget: **active conflicts & live peer `overlay.db` collisions > symbol-matched laws/ADRs > 1-hop `rests_on` ADRs > file-level specs/plans**.

### 8.2 Seeding & Ongoing Graph Gardening

- **Write-time local hints:** `add` and `edit` return top local `sqlite-vec` + anchor candidates so the writing session links immediately at zero API cost.
- **Propose-only backfill (1,071 live entries) & hygiene:** Extend `tracker-hygiene` and `context-miner` with a graph-gardening mode that proposes upgrading untyped prose `[[cites]]` to typed relations (`rests_on`, `implements`, `duplicates`), suggests missing symbol anchors, and flags latent semantic ADR contradictions for human/Opus review—never auto-committing unreviewed edges.

---

## 9. ADR Alignment Check

| Existing ADR / Spec | Impact | Action Required |
|---|---|---|
| `2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone` | **Aligned** | Committed `.md` files remain sole durable store; `derived.db` stays regenerable; `overlay.db` holds only transient liveness-scoped operational state. |
| `2026-12-08-codescout-boxes-are-the-one-record-of-decisions-and-tasks` | **Aligned** | `overlay.db` holds ephemeral live-session operational pointers, mirroring `consumer.db`'s boundary. |
| `2026-12-07-codescout-publishes-a-versioned-read-contract-for-box` | **Version Bump** | Follows the ADR's own rule: separating `proposed` from `in_force` and adding `conflicts`/`scope` bumps `READ_SCHEMA_VERSION` `1` → `2` and updates pinned contract tests + `consumer`. |
| `2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit` | **Protected** | `anchored-entries` emitter untouched until S2 hits `150/150` (~`2027-01-10`); post-S2 delivery enforces `<= 2,048 B` priority cap. |
| `2026-12-13-prompt-engineering-graph-design` | **Fulfilled** | Executes its planned trigger ("Revisit when: a second box needs `neighbors` or `path` → move those verbs into Rust"), consolidating `graph`/`neighbors`/`path` into core `box graph` and keeping `compose.py` in `composition`. |

---

## 10. Phased Rollout & Empirical Gates

Per [what-codescout-owes-an-agent.md](../../../docs/conventions/what-codescout-owes-an-agent.md), every slice runs in a linked worktree (`.worktrees/<slice>`), states resident prompt byte deltas before/after, and gates quality claims on offline replay + a two-tier seeded eval:

1. **Slice 1 — Unified `derived.db` Graph Substrate, Closed-World YAML Shapes, Datalog Kernel & `--rel`:**
   - Bump `derived.db` `SCHEMA_VERSION`: add `anchor` table (`path#symbol` -> `path` rollup + `anchor_scope` `'full'|'signature'|'contract'|'proof'`), `canonical_rel` (including `verified_by`) + `origin` (`body_rel`, `frontmatter_ref`, `prose_cite`) with ontology de-contamination (`**Root cause:**` -> `prose_cite`) and inverse-edge indexing.
   - Add closed-world YAML `relations:` shape declarations on `TypeDef` / `readme.md` (`to_types`, `to_collections`, `to_status`, `min`, `max`, `when_status`) and embed the in-memory Rust stratified Datalog checker (`crepe` or `datafrog`) emitting Rattle-style structured failure witnesses.
   - Add `--rel` / `--unrel` and core relation flags on `add` and `edit` (1-call status + relation updates).
   - Add `box check` graph findings (`shape_violation`, `broken_relation_target`, `relation_cycle`, `dependency_abandoned`, `active_conflict`, `stale_supersession_cite`) and replace ad-hoc file scans in `anchored.rs` / `timeline/load.rs`.
2. **Slice 2 — Normative Conflict Engine, Transitive `SUSPECT` & Core `box graph` Verb:**
   - Cross-box judged anchor-clash gate + local `sqlite-vec`/BM25 candidate conflict shortlist on `add`/`edit`/`reaffirm`.
   - Separate `proposed` from `in_force`, bump `READ_SCHEMA_VERSION` to `2`, and extend `SUSPECT` to cycle-safe multi-hop BFS across `rests_on` and `implements` for all `judged` types (`decision`, `law`, `memory`, `fragment`).
   - Ship Rust `codescout box [<key>] graph` (`--in|--out|--both`, `--rel`, `--depth`, `--to`) and retire `composition`'s `graph.py`, `neighbors.py`, and `path.py` (keeping their tests as acceptance fixtures).
3. **Slice 3 — Work DAG (`--ready`), Enriched `show`/`find`, Backfill & Post-S2 Push Delivery:**
   - Ship `list --ready` + transitive downstream unblock fanout term in `ranking.rs`.
   - Enrich `show` (1-hop edges) and `find` (hybrid lexical + `sqlite-vec` + 1-hop graph authority reranking; verify via offline corpus replay that root `box find` surfaces ADRs without regression).
   - Run propose-only `tracker-hygiene` / `context-miner` gardening sweep to backfill typed edges & anchors on the 1,071 live entries.
   - *Gated after S2 reaches `150/150` (~`2027-01-10`):* enable priority-budgeted (`<= 2,048 B`) KG `path_delivery` in `box at` / MCP tools.
4. **Slice 4 — Live Multi-Session & Worktree Overlay (`overlay.db`) + Two-Tier Eval:**
   - Build `<resident>/<repo>/overlay.db` (`Liveness`-filtered) updated incrementally by `scratch add --kind plan --anchor/--rel`, `take`, unmerged worktree decisions, and observed live peer edits; wire into `take` double-claim gate, `add`/`edit` peer warnings, and `show`/`at`.
   - Run **two-tier seeded evaluation** (e.g. Sonnet + Haiku/Opus arms) on seeded cross-box ADR conflicts, transitive drift blast-radius, and multi-task dependency chains, measuring contradiction catch rate, dependent coverage, and total turn/token cost against baseline.
