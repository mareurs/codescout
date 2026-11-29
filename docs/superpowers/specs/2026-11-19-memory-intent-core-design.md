---
id: '85c4ac55430ef267'
kind: spec
status: approved
title: 'Memory by intent: one Rust core that adds, fixes and records state, called by a thin `memory` tool now and by box verbs later (design)'
tags:
- memory
- tool-surface
- boxes
- cap-14
topic: memory intent core
anchors:
- src/memory/guarded.rs#guarded_section_write sha256:7de750e22984d3fe4391f7a924a746ac752652a335f28c6fdc81682b68006ffb
- src/memory/anchors.rs#update_anchors_on_section_write sha256:73d149c1a96c125e70ae7422e89afcbdc9fa1112b217e3393c5c94e924feab07
- src/memory/intent/topic.rs#apply sha256:817ce4c83d5af166485c26b2e06189d54d729cad37177b5eb7396a5480fa9c03
- src/memory/intent/boxes.rs#box_add sha256:74905e8dc550d6e1e17adce6703fe5e37559c1e32bb14529cd0e128ba4589ae1
- src/tools/memory/mod.rs#Memory/is_write sha256:b41bd429ec7165888dc92f9e95c0bce5fa27ce7cc47c6efa09ca9d8963106654
---

# Memory by intent: one Rust core that adds, fixes and records state, called by a thin `memory` tool now and by box verbs later (design)

**Status:** approved by the operator on 2026-11-19 ("ok, continua"), after one builder check and a peer review by session `codescout-1d`. The four open questions were answered the same day (§ Open questions for the operator). Nothing is built.
**Date:** 2026-11-19.
**Written by:** a Claude Code session (account `.claude`), from a brainstorm with the operator on 2026-11-19.
**Answers:** `docs/trackers/capability-proposals.md` `CAP-14`, and the bug `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md`.

## Intent

The operator wants a simpler interface for the agent, with more power behind it. The agent states what it wants: "add this fact", "correct this line", "the state of X is now Y". The tool does the technical work. The agent does not know about sections, shrink guards or anchors.

An error reaches the agent only when it is a real exception: a case that the tool cannot decide alone. Today an error is often a lesson on how to use the tool. The shrink guard, for example, tells the agent that `write` replaces the whole topic.

The operator also wants memory seen more widely. State and research notes belong in boxes, where they get a status and an end.

## Evidence

Measured 2026-11-19 in `.codescout/usage.db`, window 2026-10-20 10:48 to 2026-11-19 10:03, 1691 `memory` calls. The instrument records MCP calls only, and 489 `memory` rows (2026-10-21 to 2026-11-04) have no `input_json`, so their action is unknown.

| Route | Success | Error | Note |
|---|---|---|---|
| `memory(read)` | 711 | 43 | |
| `memory(write)` | 240 | 3 | 121 topics; mean 5358 B, max 16006 B, 23 writes over 10 KB; 1,286,124 B in total |
| `edit_file` on `.codescout/memories/` | 282 | 31 | More than `write`. 12 of the 31 errors are `worktree_activate_required` |
| `memory(action="edit")`, an action that does not exist | 0 | 5 | 4 sessions, each with `old_string` and `new_string` |
| `remember` / `recall` / `forget` | 5 / 32 / 1 | 0 | |
| `delete` | 110 | 0 | 5 sessions |
| `refresh_anchors` | 39 | 0 | 3 sessions |

Other facts, each checked on 2026-11-19:

- **`edit_file` on a memory file leaves the anchors stale.** Probe: `memory(write)` of a scratch topic that cites `src/lib.rs` gave an anchor for `src/lib.rs`. An `edit_file` `insert_after` that cited `src/main.rs` left the sidecar unchanged. The scratch topic was deleted.
- **The most rewritten topic was a state, not a fact.** `research/effort-steering/current` got 30 `write` calls in the window. It is now deleted: only `.codescout/memories/.history/research/effort-steering/current.md` remains.
- **Topic shapes.** `.codescout/memories/` holds 158 `.md` files, and 75 of them are old copies under `.history/`. The 83 live topics match `memory(list)`. Of the 83, 40 carry a date in the name and 8 contain `-state`.
- **Tool surface.** `tool_surface_report_lengths` at `617771a76`: `memory` is 2206 characters (185 description, 2021 schema). The total is 57443 of the budget 57574, headroom 131.
- **The edit engine is a pure function.** `perform_section_edit_ext` (`src/tools/markdown/edit_markdown.rs:400`) takes `&str` and returns `String`.
- **The memory write contract is one function.** `guarded_write` (`src/memory/guarded.rs:70`) runs the shrink check, the write and the anchor re-stamp. It has two callers today: the `memory` tool and the dashboard.
- **A box declares its schema.** A collection readme declares `entry_kinds`, `fields` (with enum values), `statuses` (with `terminal`) and `initial_status` (`docs/boxes/runtime/residuals/readme.md`).
- **A box `add` verb** checks for a live entry with the same normalised title, then calls `codescout.doc.create(collection=…, kind=…, title=…, extra=…, body=…)` (`.codescout/scripts/residuals/add.py`).
- **`recall` also searches topics.** A topic write embeds the topic into the semantic store (`cross_embed_memory`, `src/tools/memory/mod.rs:284`). The system prompt draft (`src/prompts/builders.rs:247`, `:312`), the onboarding text (`src/tools/onboarding.rs:1506`) and a `semantic_search` hint (`src/tools/semantic/semantic_search.rs:675`) teach `recall` as the way to find a memory when the topic name is not known.
- **The door is partly blind.** Since `455ec3f7c` (2026-11-19, notice from another session, not re-checked here) a call through `codescout call doc` writes one row with `tool_name = 'call:doc'` into an existing `usage.db`. Door answers carry no `_guide_hint`, and `bundled/file-provenance.py` resolves no author for a door write (horizon entry `2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes`); neither was re-checked after `455ec3f7c`.
- **Every guarded write re-stamps every anchor.** `merge_anchors` (`src/memory/anchors.rs:158`) keeps the new seed and re-hashes every carried-over path. So a write marks the whole topic as reviewed.
- **Onboarding overwrites whole topics.** The re-onboarding prompt proposes a merged version, waits for approval, then calls `memory(action="write")`; for an unprotected topic it says "Write it as normal (overwrite)" (`src/prompts/source.md:301-306`). `src/prompts/builders.rs:840`, `src/prompts/workspace_onboarding_prompt.md:98` and `src/prompts/memory-templates.md:26` also write existing topics (cited by the builder check, not re-read).
- **Re-embedding is outside `guarded_write`.** `cross_embed_memory` (`src/tools/memory/mod.rs:284`) needs the `ToolContext`; `guarded_write` does not embed.

## Goals

1. The agent adds, corrects or removes one part of a memory without resending the rest.
2. The agent records the state of a work stream with one call, and the stream can end.
3. The agent gives a short classification, and the tool decides the operation and the place.
4. Every write keeps the anchor contract of `guarded_write`.
5. The `memory` tool does not grow on the MCP surface.
6. The same core can later be called from box verbs, with no second copy of the logic.

## Non-goals

- The tool does not choose a topic or a box when the agent names none.
- `doc` and `librarian` do not change in this work.
- No surface mechanism shows box content outside its box. The operator will decide later whether one is needed.
- The existing 98 dated files and 13 `-state` topics are not migrated in this work. Migration is a separate step after the verbs work.

## Anti-goals

The work fails, even if it runs, when:

- an agent still needs `edit_file` on a memory file for an ordinary change;
- a refusal teaches tool use instead of naming a real conflict;
- an edit through the new verbs leaves an anchor stale;
- the semantic search over memories is lost.

## The model

Memory has three shapes. Each shape has one home.

| Shape | Example | Home | Changes by |
|---|---|---|---|
| Stable reference | `gotchas`, `conventions`, `architecture` | memory topic | add, fix, drop a section |
| State of a work stream | `*-state`, `research/effort-steering/current` | box entry | replace its `## Now` section; close it |
| Research note, measurement, finding, decision | `research/*-2026MMDD` | box entry | add; fix; close |

The agent classifies a write with three values:

- **`topic` or `box`**: a memory topic key, or a box key (a collection key, for example `residuals`). A call passes exactly one. (The first draft named this one parameter `where`; the built tool takes the two names, plan decision "Decisions this plan makes".)
- **`kind`**: for a box, one of the box's `entry_kinds`. A topic takes no `kind`: the topic route does not read it.
- **`subject`**: a short title. For a topic it names the section. For a box it names the entry.

## The interface

The `memory` tool keeps its name. Its actions become:

| Action | Takes | Does |
|---|---|---|
| `read` | `topic` (optional `sections`), or `query`, or `box` with `query` | Reads a topic or some of its sections. With `query` and no `topic` or `box`, it searches by meaning, as `recall` does today. With `box` and `query`, it searches that box. |
| `list` | optional `box` | Lists topics, or the live entries of one box. |
| `add` | `topic` or `box`, `subject`, `content`, and for a box `kind` and optional `fields` | Topic: appends `content` to the section `subject`, or creates that section at the end. Box: creates an entry, or refuses when a live entry has the same normalised title. |
| `edit` | `topic` or `box`, `subject`, `old_string`, `new_string` | Replaces `old_string` with `new_string` inside the matched section or entry. The name and the parameters are the ones agents already call: 5 calls in 4 sessions of the window used `memory(action="edit")` with exactly these two parameters. |
| `now` | `box`, `subject`, `content` | Box only. Replaces the `## Now` section of the live entry `subject`, of any entry kind, or adds that section when it is missing. When no live entry matches, it refuses (exception 7) and names `add`. |
| `close` | `box`, `subject`, `status`, `content` | Box only. Sets a terminal status from the box's `statuses` and writes `content` as the reason, in a `## Closed` section. |
| `drop` | `topic`, `subject` | Topic only. Removes one section. |
| `write` | `topic`, `content`, optional `force` | Writes a whole topic, as today: creates it, or replaces it behind the shrink guard and `force`. Onboarding keeps using it. |
| `delete` | `topic` | Deletes a whole topic, as today. |
| `reviewed` | `topic` | Re-hashes every anchor of a topic without changing its text: "I reviewed this memory and it is still accurate". It replaces `refresh_anchors`. |

`remember` and `forget` leave the surface; `recall` becomes `read` with `query`.

A live entry is one that `doc(find)` returns by default (archived, superseded and retired entries are hidden); closed entries stay visible and editable.

**Box entries made through MCP are not committed.** The answer says so and names the entry path. The box commit (`commit: new-entries`) comes with the CLI route in step 2.

**Write lock.** `is_write` (`src/tools/memory/mod.rs:1018`) lists the actions that take the project write lock, and any other action counts as a read. `add`, `edit`, `now`, `close` and `drop` are read-modify-write and must be in that list, or two parallel edits of one topic lose one. A test pins the list against the advertised actions, as the `doc` adapter test `an_unadvertised_or_missing_doc_action_is_not_a_write_and_every_advertised_one_keeps_its_answer` does (named by a peer review, not re-read here).

**Budget.** The new JSON schema is drafted first and measured with `tool_surface_report_lengths`, before any code. Python `json.dumps` does not give the same count with its defaults (a peer measured 1134 against 1081 for `tree`).

**First estimate, 2026-11-19 (a scratch script, not the test).** Method: `json.dumps(schema, separators=(",", ":"), ensure_ascii=False)` plus 179 characters for the `workspace` property that the server adds to every tool. Calibration: the current `memory` schema gives 1842 + 179 = 2021, which equals the test's figure. A draft with the actions `read`, `list`, `add`, `edit`, `now`, `close`, `drop`, `write`, `delete`, `reviewed` and 15 parameters gives 1470 + 179 = **1649**, which is 372 under today's 2021. The draft's descriptions are short; the final ones may be longer. The tool description (185 today) was not redrafted. So the `memory` change does not need a cut elsewhere, if the final schema stays near the draft.

## Exceptions

The tool returns an error only for these cases:

1. Neither `topic` nor `box` is given, or both are.
2. `subject` matches two sections or two live entries.
3. For `edit`, `old_string` is not in the matched section or entry. The text changed since the agent read it.
4. For a box, `kind`, a `fields` value or a `status` is not in the readme's schema. The error lists the allowed values.
5. For `add` on a box, a live entry has the same normalised title. The error names that entry.
6. A write fails on disk or in the catalog.
7. For `edit`, `now`, `close` and `drop`, `subject` matches no section or no live entry. The error lists the nearest names.
8. For `edit`, `old_string` occurs more than once in the matched section or entry. The engine refuses this case today (`src/tools/markdown/edit_markdown.rs:1027-1047`), and the core keeps that.
9. In a linked worktree, the topic is held only by the main checkout. The core refuses, as `delete` does today (`src/tools/memory/mod.rs:1226-1243`), and names the main checkout. It does not create a shadow copy. *(Session's call.)*

**Negative results name their scope** (`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`). Exceptions 1, 3 and 7 carry the scope they searched on the error itself, the ADR's third mechanism: the directories read (primary, worktree, inherited) for a topic, or the collection key for a box. `read` with `query` and no hit names the store it searched (memory topics, or the one box). A hit list that is not empty carries no scope note. Every error carries a corrective hint (`docs/PROGRESSIVE_DISCOVERABILITY.md` Pattern 5). Exception 4 lists the allowed values from the readme, which is that document's Pattern 7: a vocabulary carries its own domain.

**Re-embed failure.** When the file is written and the re-embed fails or no embedder is present, the answer says so, on the MCP path as on the CLI path, so the semantic store cannot drift in silence.

Everything else is decided in code. A missing section is created. Anchors are re-stamped. A state replaces only `## Now`.

## The architecture
> **Amended 2026-11-19, after step 1 was built.** The built tool departs from this section in two places. Both follow the plan's decision (`docs/superpowers/plans/2026-11-19-memory-intent-core-step-1.md`, "Recon findings" 2 and 6, and the decision "The `doc` handle lives on `Agent`", approved by the operator): the box route uses the registered `doc` tool, and re-embedding needs the MCP `ToolContext`. Step 2 must settle both before a CLI entry point calls the core (Goal 6):
>
> - **The core has MCP types in its signatures.** The box route (`src/memory/intent/boxes.rs`) takes `&dyn crate::tools::Tool` (the `doc` tool) and `crate::tools::ToolContext`, and returns `serde_json::Value`. The paragraph below says the core "has no MCP types in its signatures" and "returns a typed result"; only the topic route (`src/memory/intent/topic.rs`, `text.rs`) does. So a CLI caller of the box route today needs a full codescout `ToolContext` (an `Agent` and an LSP manager), not the librarian context that `codescout call` builds. Step 2 must give the box route a typed request and result over the librarian's own create, get and update code, or decide to build that `ToolContext` in the CLI, and record which.
> - **Re-embedding is not a core function.** It is `reembed` in the MCP tool (`src/tools/memory/intent.rs`), through `cross_embed_memory(ctx, ...)`, with no explicit store handle. § Semantic store below says the core exposes it with one. Step 2 must move it behind a function that takes a store handle, so that the CLI path calls the same code and says so in its answer when it cannot reach the store.
>
> Task 6 of the plan also changed behaviour text in this spec, not only parameter names, to match the built tool. Each change is a decision of the build:
>
> - § The model, the classification bullet: the one parameter `where` became two, `topic` and `box`, and a call passes exactly one.
> - § The model, the `kind` bullet (changed by this amendment): a topic takes no `kind`. Before, it said that `kind` is optional for a topic and defaults to `fact`.
> - § The interface, `read` row: a topic read takes `sections` (some sections) instead of an optional `subject` (one section), and `box` with `query` searches one box.
> - § The interface, `add` row: `kind` is taken for a box only.
> - § The interface, `close` row: `content` is written as a `## Closed` section, which replaces one that is there, instead of being appended.
> - § The interface: the definition of a live entry was added (what `doc(find)` returns by default; closed entries stay visible and editable).
> - § Exceptions, exception 1: "neither `topic` nor `box` is given, or both are", instead of "`where` names no topic and no box, or both".
> - § The architecture, the Search paragraph: `read` with `query` and a `box`, instead of a box `where`.
> - § Tests that decide it: "`read` with `query` and a `box` returns entries of that box only", instead of a box `where`.
>
> One exception was added in the final fix wave: in a linked git worktree, `add`, `edit`, `now` and `close` with `box` are refused and name the main checkout, because the `doc` tool resolves the box and its entries to the main checkout's files and writes a fork of the entry in the worktree, which the box then no longer lists (whole-branch review finding C1). Box reads work there. A worktree-aware box route is a step-2 item.

One new module, `src/memory/intent.rs` (name is the builder's call), holds the core. It has no MCP types in its signatures. It takes a resolved project root, the memory directory and a typed request, and returns a typed result.

Topic path: read the topic, compute the new text with `perform_section_edit_ext`, then write through the one guarded write function in `src/memory/guarded.rs`. That function gains an explicit mode: **whole topic** (today's `guarded_write`: shrink check, atomic write, full anchor merge) or **section scope** (no shrink check, atomic write, anchor merge limited to the edited section, below). Both modes live in one function, so a caller cannot get the write without the anchor step; that is how the dashboard bug happened (`docs/issues/archive/2026-09-08-dashboard-memory-write-bypasses-the-shrink-guard-and-the-anchor-update.md`).

Box path: resolve the box from its collection key, load the readme schema, validate the request, then create or update the entry through the librarian's own create and update code. The core does not shell out to `codescout box`.

**Anchors.** A section verb re-stamps only the anchors that the edited section cites, and adds the anchors of new paths. Every other anchor keeps its old hash, so the staleness signal of the untouched sections survives. This needs a scoped variant of `merge_anchors`. A `drop` prunes the anchors cited only by the dropped section; without that, `merge_anchors` keeps a carried-over path while its file exists (`src/memory/anchors.rs:158`) and the sidecar holds an orphan. *(Session's call.)*

**Shrink guard.** The guard keeps protecting a whole-topic `write`. The section verbs do not run it, because their effect is scoped to one section by construction: a `drop` of a large section is the intended result, not a mistake. *(Session's call.)*

**Semantic store.** Re-embedding stays a separate step after the write, as `cross_embed_memory` is today. The core exposes it as its own function with an explicit store handle, so the MCP tool and the later CLI entry point both call it. A CLI path that cannot reach the store must say so in its answer rather than skip it in silence. *(Session's call.)*

**Search.** `read` with `query` and no `topic` or `box` searches memory topics, as `recall` does. `read` with `query` and a `box` searches that box's entries through the librarian's semantic find. It does not search outside that box: that is the surface mechanism the operator deferred. *(Session's call.)*

The `memory` tool in `src/tools/memory/mod.rs` parses input, calls the core and formats the answer. A later CLI entry point (`codescout mem …` or a box verb carried by the binary) calls the same core.

**Why a core boundary now.** Two concrete callers are named: the MCP tool now and the CLI later. `guarded_write` already shows the cost of the other way: the dashboard was added as a second caller without the shrink check and the anchor step (`docs/issues/archive/2026-09-08-dashboard-memory-write-bypasses-the-shrink-guard-and-the-anchor-update.md`).

## Approaches

Three were considered. The operator picked C on 2026-11-19.

- **A. A thin MCP tool only.** Measurable today, with guides, hooks and provenance. It limits the power to what one schema can express, and it gives no composition.
- **B. Rust verbs carried by the binary only (CLI, runtime box).** No MCP surface and room for bulk work. Today it cannot be measured, gets no guide at the moment of the call, and its writes have no author in `file-provenance.py`.
- **C. One core, two entry points (picked).** Step 1 builds the core and the thin MCP tool. Step 2 adds the CLI verbs once the door records usage. It costs a parity test between the two entry points.

Rejected: box verbs in Python (the operator asked for Rust, and the shrink and anchor code is in Rust); a memory-aware `edit_file` (the agent would still need headings and actions).

## Constraints

- **Budget.** `tool_surface_under_budget` (`src/server.rs`) must stay green. The new `memory` schema must not exceed 2206 characters, measured by `tool_surface_report_lengths`.
- **Prompt surfaces.** The removed actions are named in `src/prompts/builders.rs`, `src/tools/onboarding.rs`, `src/tools/semantic/semantic_search.rs`, `long_docs` of the `memory` tool and the fixture `tests/fixtures/prompt_surfaces/build_system_prompt_draft_empty.md`. They change together, under the rules of `src/prompts/README.md` (including when to bump `ONBOARDING_VERSION`).
- **Worktrees.** The core resolves the memory directory as the tool does today (`resolve_memory_dirs`), so a pinned worktree keeps working.
- **Private store.** `private=true` has no anchors; `guarded_write` takes `None` for the anchor root there, and the new verbs keep that.

## Tests that decide it

- `add` of a section to a topic with ten sections leaves the other nine byte-identical.
- `add` and `edit` that cite a new path add that path's anchor to the sidecar.
- `edit` with an `old_string` that is not present changes nothing and returns exception 3, naming the scope searched.
- `add`, `edit`, `now`, `close` and `drop` are write actions for `is_write`; a test pins the list.
- Two parallel `add` calls to one topic both land.
- A `drop` removes the anchors cited only by the dropped section and keeps the others.
- `now` on an entry with a `## Now` section changes only that section; on an entry without one, it adds it.
- `close` with a status that the readme does not mark `terminal` is refused with the allowed values.
- `read` with `query` returns the hits that `recall` returns today, for the same query.
- An `add` to one section leaves the hashes of the anchors cited only by other sections unchanged.
- `read` with `query` and a `box` returns entries of that box only.
- `now` with a `subject` that matches no live entry changes nothing and names `add`.
- `reviewed` re-hashes every anchor of a topic and leaves its text byte-identical.
- `write` over an existing topic still refuses a shrink over half without `force`.
- The answer of `add` to a box says the entry is not committed and names its path.
- The new schema is at most 2206 characters.

## Open questions for the operator

Asked on 2026-11-19, after the builder check and a peer review by session `codescout-1d`. **The operator accepted all four recommendations on 2026-11-19** ("da la toate"):

1. **`write` on an existing topic** stays as today, with the shrink guard and `force`. The onboarding prompts do not change.
2. **State.** `now` works on a live entry of any kind and refuses when the entry is missing, naming `add`. The 8 live `-state` topics get a new stream box at migration and use `edit` until then.
3. **Commit.** A box entry made through MCP is not committed, and the answer says so. The box commit comes with the CLI route in step 2.
4. **"Reviewed, still accurate"** stays, under the name `reviewed`, replacing `refresh_anchors`.

Rejected alternatives: onboarding moved to section verbs; `now` that creates the entry; a box commit from an MCP tool; removing the reviewed action.

## Left to the builder

- The module name and the type names.
- The exact parameter names, if a shorter name keeps the schema under budget.
- How `subject` is matched (exact heading, normalised heading).
- The order of the step-1 tasks.

## Revisit when

- The door records usage and step 2 starts.
- A measurement after step 1 shows agents still use `edit_file` on memory files.
- The budget forces `memory` off the MCP surface.
