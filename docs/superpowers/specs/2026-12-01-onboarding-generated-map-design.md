# Onboarding as a generated map: design

**Status:** implemented on branch `feat/onboarding-generated-map` (not merged). The project row is not wired; see "The map".

## Intent

After onboarding, an agent knows how to use the boxes, knows where to find information, and has a map of the project that leads to it (operator, 2026-12-01). Priority order: result quality, then audit, then context.

## Goals

- The agent gets a map before its first step: one row per question, one place per row.
- The map is computed from the boxes, the memories and the project files at activation, so it shows what exists now.
- A new repository can file its first box entry without a refused call.
- Onboarding asks its questions through the agent that talks to the user.

## Non-goals

- A new command, a new tool or a new tool parameter.
- Changes to what a box is. Sibling work on box queries and roles ([[2026-12-01-typed-area-tagged-knowledge-across-boxes-one-query-by-kind]]) stays separate. The map reads what it ships.
- Workspace mode. It keeps today's flow until this design is measured on single-project repositories.

## Anti-goals

- A map that copies content. A row names a place, and a place can be read.
- A map that grows until the client trims it.
- An onboarding that writes a hosted or paid choice nobody made ([[2026-12-01-onboarding-writes-a-hosted-embedding-model-nobody-chose]]).

## What constrains it (verified 2026-12-01)

- The MCP `initialize.instructions` channel is cut at 2048 characters. The static slice is capped at 1900 in `STATIC_SLICE_CHAR_BUDGET`, and `build_server_instructions` trims the dynamic block at a line boundary. A fresh repository's whole text measured 1445 characters.
- Text in the first tool response is read and mostly not acted on. The same line in `.codescout/system-prompt.md` was followed in 6 of 6 runs, and in the output of the first `codescout box` call in 0 of 6 (`src/prompts/README.md`, rule 11). A map must therefore fit the persistent channel.
- `.codescout/system-prompt.md` is the `UserAuthored` segment. It overflows to the first response when it does not fit. In this repository it is 5,832 bytes and overflows.
- `persistent_status_segments` drops `Substitutable` segments. A map that is `Substitutable` never reaches the persistent channel.
- Memory topics have no description field. A topic's first prose line is usable for most topics and useless for some (a table in `domain-glossary`).
- No collection readme in this repository has a `summary` line. The root view takes the first sentence of the readme body (`collection_line`, `src/cli/boxes/open.rs`). `template:` is a readme key, and 29 of 46 readmes have it. `adr` is a template of this repository, not a built-in one, so a fresh repository has none.
- The dynamic block has 681 characters (2048, less a safety margin of 48, less the static slice of 1319). `drop_plan` drops whole segments by priority and restores none.
- A 5,832-byte prompt drops the map first and then itself, so both end in the first response unless the map ranks above the prompt.
- The client takes the instructions once for each conversation. `refresh_instructions` changes only the server's copy.
- `box new` in a fresh checkout is refused until `/.codescout/derived.db*` is committed in `.gitignore` ([[2026-11-29-box-new-in-a-fresh-repository-is-refused-until-the-derived]]).

## Approaches

1. **A segment generated in the server (picked by the operator).** A pure function renders the map from sources. It is persistent, current and needs no call. It costs channel bytes and a description line on memories.
2. **The map is the root view of `codescout box`.** One surface. Without the companion the agent has to call it, so it has nothing before the first step. With the companion, the SessionStart hook shows it already.
3. **A file written by onboarding.** The least code. It goes stale.

## Decision

**Decision:** codescout renders the map at activation from memories, box collections and project files, and puts it in the persistent part of the server instructions. Onboarding writes only what cannot be computed.

**Context:** today's onboarding writes six memories and a system prompt by a subagent that cannot ask the user. In a headless run it skipped its own gate. Its closing text points at `librarian` and `doc`, and only one template line names `codescout box`.

**Consequences:** easier: the map is right after a box is added, and any MCP client gets it. Harder: the 2048 limit is shared with the static slice and the user's prompt, and a memory needs a useful first line.

**Change scenarios absorbed:** memories move into boxes (proposed ADR), a box or a role appears, a client without hooks. Each changes only the gatherer.

**Revisit when:** the find test shows no gain, or the map does not fit, or the memories-in-boxes ADR is accepted *(triggered 2026-12-21 by [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]], Variant A; see the 2026-12-21 amendment under "The map" below)*.

**Confidence:** medium. The placement is measured. The value of the map is not.

## The map

As built (`src/map/mod.rs`, `render`): a header line `Project map (read before searching):`, then at most 8 rows of `- label: place`, at most 500 characters (fixed `MAP_BUDGET`, kept for parity with `scripts/evals/onboarding-map-find-test/make_map.py`):

```
Project map (read before searching):
- commands: memory development-commands
- traps: memory gotchas
- architecture: memory architecture
- 3 more topics: memory(action="list")
- bugs: codescout box quality/bugs
- decisions: codescout box knowledge/adr
- 2 more collections: codescout box
- anything else to record: codescout box add
```

- **Memory rows.** At most 3 rows by name, the first existing topics of this fixed list: `development-commands` (label `commands`), `gotchas` (`traps`), `architecture`, `conventions`, `domain-glossary` (`glossary`), `project-overview` (`overview`). Every other topic folds into one `N more topics: memory(action="list")` row. Topics are the top-level `*.md` stems of `.codescout/memories/`.
- **Box rows.** `bugs` (a collection with template `issues` or key `bugs`/`issues`), `decisions` (template `adr` or key `adr`), `frictions` (key `frictions`); the collection called as the label first, else the first by address; no duplicate address. The rest are one `N more: <addresses> (codescout box)` row: `N` counts every collection with no row of its own, and the addresses are the largest of them, at most 3, by entry count (the `.md` files directly in the collection folder, the readme and links not counted), then by address. The root ledger and empty collections are not named. A name is added only after the rows are settled and only while the map stays at or under 420 characters; the first that does not fit ends the list. With no name the row is `N more collections: codescout box`. Collections come from `collection_addresses` and `parse_schema`; entries are counted from the directory listing, no entry is read, and ended collections are dropped.
- **Project row (`entry points: ...`).** Rendered when `MapSources.entry_points` is set. It is not wired: `gather` always passes `None`, so no map shows it. It stays open because the project files give `cargo test` where the real build command is `./scripts/gate.sh` (see "Open questions"); the horizon entry "Wire the map's project row or drop it from the design" holds the decision.
- **Last row, always:** `anything else to record: codescout box add` when the root ledger exists (`MapSources.root_ledger`, set by `gather`), else `boxes: run codescout box; it says how to make the root ledger`, because `codescout box add` refuses without the ledger.
- **When the rows do not fit** (more than 8, or over 500 characters), they drop in this order: the project row, then box rows from the end, each dropped box counted in the `N more` row. Named memory rows never drop: with every box row and the project row gone, the rows are six and well under the budget (pinned by `memory_rows_fit_when_every_other_row_has_dropped`). The header and the last row stay.
- **Root.** `gather` reads the root it is given, so a linked worktree reads its own checked-out boxes and memories, not the main checkout's.
- **Channel.** The map is the `Map` segment, persistent and above the user's prompt. A map over the remaining channel budget overflows whole to the response block, as `UserAuthored` does; no map was measured in the response channel; the 0 of 6 measured there was a one-line `scribe` pointer in the first `codescout box` output (`src/prompts/README.md`, rule 11), a different text. The room for the map is not fixed: it is the 2048-character limit less the safety margin, the static instructions, the anchor segments (header, active project and worktree lines, which grow with the paths) and the trim note (`drop_plan`). The map has two forms, with and without the names in the `N more` row; `persistent_status_segments` takes the named one unless `drop_plan` drops more segments with it than with the short one, so the names never cost the map, the user's prompt or any other segment its place. When both forms drop the map, the named form is carried whole in the response block. The horizon entry "The map's render takes the channel's remaining budget" holds the follow-up.

### Amendment 2026-12-21 — `memories/` box first (Variant A)

Triggered by [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]:

- **When a `memories/` box exists** (one or more collections under `docs/boxes/memories/`): render `- memories: codescout box memories` (instead of legacy `memory <topic>` rows) and `- traps: codescout box <laws>` (when a `laws` collection exists). Ignore `.codescout/memories/onboarding.md` (retained only as the onboarded marker for `project_hints`). Do not double-count `memories/*` collections in the `N more` row.
- **Fallback when no `memories/` box exists:** keep the legacy `.codescout/memories/` topic rows described above for unmigrated repositories.

## Calls made by the author

- The map is rendered in any mode for the focused project. Only the write flow of onboarding stays as it is for a workspace, so the workspace prompt and its synthesis stay. This leaves two flows until workspace mode is redesigned.
- The model is not asked. Onboarding writes the recommended option when it needs no URL and no key, and leaves the built-in default otherwise. It reports the choice and the line to change in one sentence. The repository-name elicitation stays as it is.
- As built, the map reaches the tool-response block only when it overflowed the persistent channel. After `workspace(activate)` to another project the conversation's instructions keep the first project's map. The project row is not wired, and no tool returns the map later. The horizon entry "Carry the project map in the activate and onboarding responses, or recompute the instructions after a project switch" holds the follow-up.
- The `onboarding` memory stays as the marker that a project is onboarded (`project_hints` reads it). The version and refresh machinery goes, with `refresh_prompt` and `force`, because no prompt is generated any more.
- The find test runs in a plugin-free profile. The companion's SessionStart hook already shows the root view of the boxes before the first step, so with it on "no onboarding" is not a clean arm, and with it off the result is not normal use. The report says so.
- The generated prompt's `scribe` pointer is dropped, because the static slice has one. Cost: the single-project flow no longer writes a system prompt, so README rule 11 leans on the `server_instructions` line, measured 0 of 6 (old threshold) against 6 of 6 for `.codescout/system-prompt.md`. A re-measurement with the count threshold is open.

## Open for the operator

Both decisions are made (operator, 2026-12-01, "as you recommend").

1. **The user's prompt and the map.** The map ranks above the user's prompt, held to 500 characters. The prompt overflows to the first response, as a long prompt does today.
2. **`.gitignore`.** Onboarding writes the lines and returns the commit line. The main agent asks the user and commits. It costs one question, and the first box write after it is not refused.
3. **Paid test.** The find test is paid and small. It has its own pre-registration (`docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md`) and its own cap, and it waits for the operator's go on that document.

## Parts

1. `src/map/mod.rs`: `MapSources` (memory lines, box rows, entry points, build command) and a pure `render(&MapSources, budget) -> String`. No trait. The test is on strings.
2. `src/map/gather.rs`: reads memories, box readmes and project files. It reads no box entry. The memory half and the box half are separate functions, so each can be replaced.
3. `ProjectStatus` gets the map. Its segment ranks above or below the user's prompt (open question 1), and it is rendered to a byte budget that is computed after the prompt. The `TRIGGER` comment in `build_project_status_segments` (a second droppable segment makes `MAX_NAMED_DROPS` live) applies.
4. `onboarding`, server part: write the config as in "Calls made by the author"; add the derived-index line and the lock lines to `.gitignore` and return the commit line (open question 2). Onboarding does not make the root ledger: the first bare `codescout box` after the `.gitignore` line is committed makes it (`make_box` in `skeleton.rs`).
5. `onboarding`, agent part: write `development-commands` and `gotchas`, each with a first prose line that says what the topic answers. No subagent, no system prompt draft, no CLAUDE.md step. A `system-prompt.md` holds only rules of the user.
6. `handle_already_onboarded`: one line, with no topic lists.
7. The old single-project slice is removed, with the memory templates that only it used. `ONBOARDING_VERSION` and its refresh machinery go (see "Calls made by the author").

## Test before code

The map is made by a script on a fixed clone of this repository, without `CLAUDE.md`, and measured. The script picks the rows by the rule in "The map" and is what the Rust must match. The clone has two workspace projects, and the test reads the root one. Rust is written only if the test passes.

- **Questions:** about 14, with a known answer and a known place. About three have no answer in the repository, and the right answer is that. Two are writing tasks: file a bug, and file a decision.
- **Arms:** no onboarding; today's onboarding output; the map in the persistent text; the map in the first tool response; the place given in the prompt (positive control).
- **Measures:** correct answer with a cited source, first call to the right place, calls and tokens to the answer, invented answers on the questions without one, and, for the writing tasks, whether the agent searched first and used the right box.
- **Models:** Sonnet decides. Haiku is a reference.
- **Decision rule:** set in a pre-registration before any paid run, from a pilot's range.

## What is left to the builder

Names of functions, the exact wording of rows, the handling of a repository with no box, and the order of tasks. Also: whether a collection's template is known from its readme (the `template:` line in the box view is shown; where it is stored was not read).

## Open questions

- Does the build command in the map come from the memory `development-commands` or from the project files? The files give `cargo test` where the real one is `./scripts/gate.sh`.
- Does an unfinished map (no memory yet) say "run onboarding"?
- A peer session changes the box read path (`1df022c70`). The gatherer should use its functions, so the order of work is agreed before code.

## Spending

None for the design. The find test has its own pre-registration and its own cap.
