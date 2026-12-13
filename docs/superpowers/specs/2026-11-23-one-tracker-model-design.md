---
id: '8c85f7ea789fe0df'
kind: spec
status: draft
title: 'One tracker model: every tracker is a box, and tracker-conventions keeps only what nothing else teaches (design)'
anchors:
- src/librarian/tools/append_entry.rs#call sha256:f07475cffada39ea8da9829e3726ca2178ed560183bd22325941d8bfbd0ae0f9
- src/prompts/mod.rs#SECTION_WAIVERS sha256:f9898d5d629eba9d43a62a36c74edc8c6a66b301492cc5701145973d917325d6
- src/prompts/guides/tracker-conventions.md sha256:6374fc655d58e3958e10c0f99c66dec51761c903e8d831d7726c4e70293ed527
- src/librarian/tools/mod.rs#rekey_prefix sha256:20f39b0b70f4ce309f1b465136a0ebe6cf4f7d984503d2809dacc890975a5b1f
---

# One tracker model: every tracker is a box, and tracker-conventions keeps only what nothing else teaches (design)

**Status:** draft, 2026-11-23, for operator review. It applies the `CLAUDE.md` IRON LAW (`412731077`). It changes the parent spec `docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`: § Repo scope (legacy mode) and § `get_guide`. The migration tools stay those of Plan L-E (`docs/superpowers/specs/2026-11-15-tracker-migration-design.md`).

**Later changes (checked against the code 2026-12-13).** The guide cut is done: `86c7fc926` (2026-11-23) made `tracker-conventions` one small undeclared topic (24 lines today) and removed its section machinery and tests, so the § Measured state row for the guide (370 lines) and the 12,928 B figure describe the state before that commit. The machinery under § Machinery removed (`append_entry` allocation, high-water marks, `entry_prefix` ownership, `rekey_prefix`) is still in the code. The guide gained `<!-- @seg -->` markers on 2026-12-13, which moved its hash and changed no sentence. The hash of `append_entry.rs#call` moved through module moves (`entry_section`, `markdown::frontmatter`), the removal of the old catalog from the code and its tests, and one hint text; the allocation and high-water code this spec removes is unchanged.

## Decision

1. Every tracker under `docs/trackers/` is a box: a folder under `ledgers/`, `streams/` or `temp/` with a `readme.md` and one or more entry files. A tracker with one record is a box with one entry.
2. The flat format (one markdown file per tracker, `PREFIX-N` sections, `append_entry`, id counters) ends. No second model stays beside the box.
3. `get_guide("tracker-conventions")` keeps only what no box and no other prompt surface teaches. Everything else is deleted, not moved.

Operator rulings, 2026-11-23: "drop flat-trackers entirely and have folders for all trackers with a small frontmatter/readme and entries even if just 1"; for the guide, "keep VERY few things that box don't cover or any other prompt surface".

## Why, by the IRON LAW

- **Simplicity.** Today an agent must learn two models: flat trackers through `doc` (`append_entry`, `entry_prefix`, high-water marks, prefix ownership) and boxes through `codescout box`. After this change it learns one.
- **Natural for an agent.** A folder with a readme and one file per record is the shape of `docs/issues/` and of most repositories.
- **Known patterns.** Files, folders and git merges replace server-allocated counters.
- **Token economy.** The first `append_entry` on a flat tracker ships 12,928 B of guide text (measured in `docs/boxes/quality/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md`). A box readme is read anyway, and `codescout box help` is one card.
- **Few turns.** No id allocation step and no guide that must be read before a write.

What it costs: the migration of every flat tracker, once. Old `PREFIX-N` tokens stay as headings inside migrated entries (parent § Legacy tokens), so old text keeps a second citation form that nobody writes new.

## Measured state, 2026-11-23

| Fact | Value |
|---|---|
| Flat `.md` files directly under `docs/trackers/` | 85 |
| Of those, declaring `entry_prefix` | 52 |
| Boxes | 10: 7 under `ledgers/`, 3 under `streams/` |
| `src/prompts/guides/tracker-conventions.md` | 370 lines, about 30 sections |
| Occurrences of `tracker-conventions` under `src/` | 259 in 29 files |
| Box entry files with a `**Valid:**` or `**Rests on:**` line | 34 |

## The guide after the cut

| Sections today (lines) | Fate | Who teaches it instead |
|---|---|---|
| Archive through the catalog, stage both halves, re-point and verify citations, `inbound_path_citations`, green gate (13–87) | delete | `librarian.md` § Archiving / Moving Trackers and § Common Mistakes; the `move` response (`stage_hint`, `inbound_path_citations`). Identity v5 removes the citation repair for a move that keeps the filename (`2026-11-11-repo-relative-artifact-key-design.md` § Moves and renames). |
| `kind: tracker` frontmatter, status table, archiving a tracker (89–124) | delete | the box readme frontmatter; `codescout box new <template>` |
| `## Resume` states its own currency (126–137) | delete | an entry's Now (`codescout box now`) |
| Augmentation and sidecar (139–166) | delete with the machinery | the readme `fields:` |
| Ledger, prefix ownership, entry ids, counter, heading rule, no definer, compaction, guarded (168–333, except the fields below) | delete with the machinery | none needed: no new entry gets a `PREFIX-N` id |
| Bare and stem-qualified citing (267–286) | replace | the grammar below |
| `doc(action="find", kind="tracker")` querying (335–355) | delete | `codescout box list`, `find`, `show` |
| Cross-linking, `link_scan`, manual relations (357–369) | delete | `codescout box promote` and `supersede`; `librarian.md` for `doc(action="link")` |
| **Stays:** the citation grammar | keep, rewritten | no other surface teaches it: `librarian.md:20` and `:368` show `[[key]]` only in passing |

What the guide holds after the cut, one section of at most 1 KB:

- Trackers are boxes: run `codescout box`, then `codescout box <key>`.
- The citation grammar: `[[key]]`, `[[key:TOKEN]]`, `[[repo/key]]`, `[[repo/key:TOKEN]]`. A bare token resolves only inside its own document.

Delivery stays the existing route (a result that names a `docs/trackers/` path), once per session. Alternative, for the operator: delete the topic and put the two lines in `codescout box help`, so the box card is the only tracker surface.

## Machinery removed

Removed when the last known repository has migrated (parent G8: no repository is forced by a breaking release before it has):

- `append_entry` allocation, high-water marks, `entry_reservation`, `entry_prefix` and `external_prefix` ownership checks, `rekey_prefix`.

Already removed, by `86c7fc926` (2026-11-23): the `tracker-conventions` rows of `SECTION_WAIVERS` and their reason constants, and the per-shape byte tests in `src/prompts/guide_index.rs` (`tracker_conventions_ships_sections_to_each_shape_that_routes_to_it`, `tracker_write_shapes_ship_their_sections_and_only_theirs`, the `WRITE_CEILING_*` constants).

Changed in the same commit as the guide cut, because they cite deleted sections:

- `doctor` remedy strings: `src/librarian/tools/doctor.rs` lines 5795, 5882, 5899, 5919 and 8317.
- `librarian.md` lines 420–421 and 441, which send the reader to `tracker-conventions`.
- `librarian.md` § docs/trackers/ — Backing Store, Not a Docs Folder ("never read files there directly"), served with § Artifact Model on every first `doc.create` or `doc.get`. A box entry is a plain file that `codescout box show` and `read_file` both read, so the section contradicts the box model.
- `src/prompts/source.md:31`, the server-instructions line for the topic.
- `CLAUDE.md` § Session Intelligence Trackers, and `docs/TAXONOMY.md`.

The plan enumerates the rest with `references` and `grep`; the 259 occurrences are mostly tests in `src/server.rs` (84).

## Migration

- Plan L-E's commands and skill do the moves, one tracker at a time, with the user's approval per tracker. Their current state is not verified here; the plan reads it first.
- A flat tracker with no `PREFIX-N` records becomes a box with one entry, or leaves `docs/trackers/` when it is not living state (a snapshot or a policy, parent § D2).
- The L-E preconditions hold: a tracker that a skill or hook still writes by path (every `*-session-log`, `reconnaissance-patterns`, `tracker-hygiene-log`) waits for the claude-plugins change below.

## Handoff to `../claude-plugins` (design only; that repository implements it)

This section is the sketch, written before the skills were read. The handoff that follows from reading them, with the verdict per hit and the open decisions D-1 to D-5, is [`2026-11-23-claude-plugins-tracker-handoff.md`](2026-11-23-claude-plugins-tracker-handoff.md).

- **reconnaissance:** a friction or a win becomes an entry of the work stream's box (`codescout box <key> add --kind friction` or `--kind win`). The session-log template becomes a stream box made from the `worklog` template (`codescout box new worklog <key>`). No `append_entry`, no `docs/trackers/<topic>-session-log.md` path.
- **tracker-hygiene:** its detectors become `codescout box check` per box and at the root. The sweep cadence moves into the hygiene box readme.
- **Both:** cite `codescout box help` and the box readme, never a `tracker-conventions` section.

## Open questions

1. **`**Valid:**` and `**Rests on:**`.** 34 box entries carry them and `src/librarian/statements.rs` refuses a malformed `**Valid:**`. They are a second decay model beside a box's `stale_after`. Keep them as readme-declared fields (then the readme teaches them), or drop them?
2. **Archiving a closed ledger entry.** `codescout box end` archives a finished stream and refuses a ledger. No verb moves a terminal ledger entry into `archive/`. Do terminal entries stay in place, as in the `bugs` box today?
3. **Linked worktrees.** A box write is refused in a linked worktree (`.codescout/harness.md`). E6a ruling R7 lifts it for `commit: new-entries` boxes (`5c91e69a2`, not yet on `experiments`). Session logs written from worktrees need it before they move.
