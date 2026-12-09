---
anchors:
- src/librarian/lifecycle/layout.rs#place sha256:8ca4c387dca62cd0ad4e6eaa86b5d3f84d41873097dbb71c2d00086409720203
- src/librarian/lifecycle/collection.rs#DEFAULT_BOX sha256:4b95cf0aa0bde53e6afd3b3b572ef2a4af9e6253c20cd23917010114e429a550
---

# The default box layout: five boxes, by owner and by role, the same in every project

**Date:** 2026-12-09
**Status:** proposed. Nothing is built or moved by this document.
**Continues:** `docs/superpowers/specs/2026-11-24-box-collections-design.md` (a box is a folder of collections) and its section "The grouping of this repository's collections".

## Intent

The operator wants a correct default layout for the boxes of a project, so that:

1. An agent that opens any project knows where a record goes and where to read it, without a survey.
2. Everything that only codescout work produces (recon, hygiene, pika, prompt audits) sits in one box named `codescout`, and each collection of it keeps its own affairs.
3. A skill, a hook or another project (the overseer) can write or read a fixed address and be right in every project.

Operator words, 2026-12-09: "a `knowledge` box for knowledge, bugs and the like in a work box", then "B, but keep `quality`, with bugs and frictions in it instead of in `runtime`".

## Evidence (measured 2026-12-09; every number was read from files or `usage.db`)

- **Four projects, four shapes.** codescout: 9 boxes, 41 collections, grouped by role (`knowledge`, `quality`, `runtime`). MRV-poc: 21 boxes by subject or work stream, 10 of them one collection that repeats the box name (`bugs/bugs`, `adr/adr`). claude-plugins: 8 boxes by subject. overseer: 7 boxes by subject.
- **Agents address a collection by its bare name.** 11,761 agent calls of `box` since 2026-11-26: the key `bugs` 1,382 times, `quality/bugs` 688 times. 282 calls failed (2.4%). 0 failed for an ambiguous name. The box level is not how an agent finds a record.
- **The box level is for three other jobs:** the short root view, the owner of a write (skills file at fixed addresses), and the scope of an export to the maintainers.
- **A fixed address is hard-coded in many places.** claude-plugins: about 60 address lines in four skills, 3 hook sites, about 110 lines of tests and fixtures. overseer: `docs/boxes/runtime/work-streams` (`src/sources/projects.ts:36`) and `overseer/rulings` (`src/deviations/rulings.ts:17`); it reads the history of supervised projects through `box decisions --json` and `box timeline --json`, which do not depend on addresses.
- **The binary supports two levels.** `place()` in `src/librarian/lifecycle/layout.rs` accepts exactly three segments below `docs/boxes/` (box, collection, file). A fourth is `OutsideCollection`. The overseer scan reads two folder levels (`src/sources/projects.ts:255-261`).
- **A bare name shared by two collections goes to the holder in the box `runtime`** (`DEFAULT_BOX`, `src/librarian/lifecycle/collection.rs:121`); without a holder there, the address is required.
- **`codescout box mv` exists** (dry run by default): it moves a collection and rewrites the path, the address and the `[[box-collection]]` citation in tracked markdown. It does not rewrite skills, hooks or code.
- **A box of one collection was never needed by the agent** and the traffic does not split into a read box and a write box: `laws` takes 83 writes, close to the work queue (82); `adr` takes 41 writes and 208 reads. The role of a collection is its purpose, not its traffic.
- **Peer work in flight.** Session `codescout-c4` moved `hygiene`, `pika`, `recon` and `prompt-hamsa` into `codescout/`, and the 11 session logs into `knowledge-log/` (commits `13d366058`..`875d0fdc0`, 2026-12-09).

## Goals, non-goals, anti-goals

**Goals**
- One layout of five boxes, defined once, valid for every project.
- A one-line filing rule per box that an agent guesses without reading the readme.
- Fixed addresses for the collections that skills, hooks and the overseer use.
- A mechanism that makes the default come out of `box new` without a flag.

**Non-goals**
- No third address level (a box of boxes).
- No change of an entry, of a status or of a citation key beyond what `box mv` rewrites.
- No migration of another repository in this spec. Each repository gets its own plan.
- No forced move of a project's extra subject box (see "Extra boxes").

**Anti-goals** (a failure even if the layout is adopted)
- A wall that the life of one entry crosses (a bug that is fixed becomes knowledge). The role belongs to the collection, never to the entry.
- A second way to group that the agent must reason about before every write.
- A box that exists only because a template said so and stays empty.

## The layout

| Box | Filing rule (one line) | Who files | Collections (examples) |
|---|---|---|---|
| `codescout` | A codescout skill, hook or tool writes it, or it measures codescout tool use. | the skills | `recon`, `hygiene`, `pika`, `prompt-hamsa`, `tool-usage-patterns` |
| `quality` | A defect or a gap that someone found: something is wrong or missing. | agents, by hand | `bugs`, `frictions`, `review-catches`, `claim-decay`, `albert-feedback`, `probes` |
| `knowledge` | Read to learn what is true or what was decided. | agents, by hand | `adr`, `laws`, `debug`, `horizon`, `harnesses`, `probes` |
| `runtime` | Read to decide what to do next; the root ledger lives here. | agents, by hand | `runtime`, `residuals`, `open-issue-work-queue`, `work-streams`, `context-migration`, `probes` |
| `knowledge-log` | The log of one work stream, kept as history. | agents, by hand | one stream per collection, named by subject (`prompt-surface-measurement-session-log`) |

Rules that hold for all five:
- The name of a collection says its kind or, for a stream, its subject (`bugs`, `adr`, `recon`). A collection never repeats its box name, except the root ledger `runtime/runtime`, which the binary fixes.
- An area is a tag on the entry, not a folder. A collection named for an area is allowed only for a work stream.
- Probes live in the box of their domain (horizon entry `2026-11-26-probes-live-in-their-box-as-script-and-entry-so-docs-probes`). Three collections named `probes` are by design; the bare name goes to `runtime/probes`.
- **Fixed addresses (the contract for skills, hooks and the overseer):** `codescout/recon`, `codescout/hygiene`, `codescout/pika`, `codescout/prompt-hamsa`, `quality/bugs`, `quality/frictions`, `knowledge/adr`, `knowledge/laws`, `runtime/runtime`, `runtime/residuals`, `runtime/work-streams`.

### Extra boxes

A project may keep a box for a subject that is not a record of the project itself: raw captures, notes about supervised projects (the overseer's `raw` and `project-notes`). It does not make a box for a work stream or an area: that is a collection of `knowledge-log` or a tag. *(My call; see "Left to the builder".)*

## The codescout repository under this layout (41 collections become 37, 9 boxes become 5)

| Box | Collections | Moves |
|---|---|---|
| `codescout` (5) | `recon`, `hygiene`, `pika`, `prompt-hamsa` (done by `codescout-c4`), `tool-usage-patterns` | `quality/tool-usage-patterns` |
| `quality` (6) | `bugs`, `frictions`, `review-catches`, `claim-decay`, `albert-feedback`, `probes` | `codex`, `copilot-frictions/copilot`, `opencode/opencode` fold into `frictions` with a `client` tag; `windows` (37 entries, all kind `bug`) folds into `bugs` with a `windows` tag |
| `knowledge` (7) | `adr`, `laws`, `debug`, `horizon`, `harnesses`, `provenance-subsystem`, `probes` | `harnesses/harnesses` |
| `runtime` (8) | `runtime`, `residuals`, `open-issue-work-queue`, `work-streams`, `context-migration`, `system-retrospective-improvements`, `carbon-migration`, `probes` | `carbon-migration/carbon-migration` |
| `knowledge-log` (11) | the 11 session logs | done by `codescout-c4` |

Five placements are a judgement, not a measurement: `provenance-subsystem`, `horizon`, `carbon-migration`, `albert-feedback` and `harnesses` sit on the border of `knowledge` and `runtime`. The operator may move any of them; each is one `box mv`.

## Mechanism (my call)

1. **A template names its default box.** `codescout box new adr` with no address makes `knowledge/adr`; `issues` makes `quality/bugs`; `laws` makes `knowledge/laws`; `residuals` makes `runtime/residuals`; the skill templates make `codescout/<name>`. This is the "templates are presets" rule of Box v2 phase 1, applied to the box. An explicit address always wins.
2. **`box check` judges layout.** It reports a collection that repeats its box name, a skill-owned collection outside `codescout`, a collection whose summary is the template placeholder, and two collections with overlapping summaries. (This is item 6 of horizon entry `2026-12-01-typed-area-tagged-knowledge-across-boxes-one-query-by-kind`.)
3. **The root readme states the five filing rules** in one short block, and the harness text names the contract addresses. Agent-facing text states the present situation only.
4. **`box mv` does the migration**, one collection per commit, in each repository's own plan.

## Approaches

| | Choice | Why it lost or won |
|---|---|---|
| A | Roles only: `knowledge`, `runtime`, `log` | Tool-owned collections split over two boxes; the skills' addresses (`codescout/*`, already landed in claude-plugins and moved in this repository) change again; no clean scope for an export. |
| **B** | **Owner and role: `codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`** | **Chosen by the operator.** It keeps the landed skill addresses; one rule per box; the same five names everywhere. |
| C | Boxes by subject (today in MRV-poc, claude-plugins, overseer) | No two projects agree; fixed addresses are impossible; MRV-poc has 21 boxes. |
| D | One box with all collections | 41 collections in one box; passes the revisit line of the collections spec (about ten); the root view says nothing. |
| E | A box of boxes (third level) | `place()` rejects a fourth segment; overseer's scan misses it; it adds a second grouping model (Iron Law 1). |

## Decision record

**Decision:** Every project uses five boxes with fixed names (`codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`), each defined by a one-line filing rule; a collection is named by its kind, an area is a tag, and a template names its default box.
**Context:** Four projects grew four layouts. Agents address collections by bare name, so the box level serves the root view, the owner of a write and the scope of an export. Skills and the overseer need fixed addresses.
**Alternatives considered:** A, C, D and E above, each with its reason.
**Consequences:**
- now easier: a skill, a hook or the overseer writes one address that is right in every project; an agent learns the layout once; an export covers `codescout` and `quality` by box.
- now harder: a migration of four repositories (about 60 address lines in claude-plugins skills, 3 hook sites, about 110 lines of tests and fixtures; 2 addresses in overseer); five placements need a human judgement; a subject box of an existing project (MRV-poc's `retrieval-lanes`, `uat-feedback`) becomes a collection of `knowledge-log` or `quality` with a tag, and its area is carried by the collection name or the tag.
**Change scenarios absorbed:** a new skill files into a fixed address in any project; the overseer reads a new project without a mapping; a collection changes box with one `box mv`; a project adopts codescout and gets the layout from `box new`.
**Revisit-when:** a box passes about ten collections in a real project (`knowledge-log` has 11 today); more than a tenth of entries need a `knowledge`/`runtime` move in a quarter; the agent files into the wrong box more than a few times in a month (call recorder: refused or re-filed writes).
**Confidence:** medium. The two-level model and the fixed names are sound. The five border placements and the effect on MRV-poc's subject boxes are not measured.

## IRON LAW costs

1. **Simplicity:** one model (box and collection) stays; the cost is two kinds of rule (owner for `codescout`, role for the rest). Each is applied by another actor: the skill or the agent.
2. **Natural for an agent:** no cost. The bare name keeps working.
3. **Known patterns:** `codescout` is a namespace of the tool, `knowledge` and `runtime` are the two states any document system shows (reference and working).
4. **Token economy:** gain. The root view has 5 lines instead of 9 to 21.
5. **Few turns:** gain. A template makes its box with no address.
6. **Lenient:** an explicit address always wins; an old address resolves until `box mv` runs.
7. **Known by name:** none; the filing rules are stated once.

## Left to the builder

- The per-repository migration plans (codescout first, then claude-plugins, then MRV-poc, then overseer), each with its `box mv` list and the text changes that `box mv` does not make.
- The name `knowledge-log` (the peer chose it) against `log`.
- Whether `windows` and the three client collections fold with a tag or stay as they are.
- The home of the overseer's `overseer/rulings` and `project-notes` (a subject of the overseer, a change in its repository).
- The template default-box field in the template readme, and the text of the new `check` findings.

## Not verified

- The filing of the five border collections.
- That `box mv` rewrites every citation shape (only its unit test was read).
- What happens to MRV-poc's subject boxes: they were read by an analyst, not migrated in a trial.
- The effect on `usage.db` rows, which key a call by the address as typed.
