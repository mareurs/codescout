# Onboarding as a generated map: design

**Status:** draft, awaiting the operator's approval. No code exists.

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

**Revisit when:** the find test shows no gain, or the map does not fit, or the memories-in-boxes ADR is accepted.

**Confidence:** medium. The placement is measured. The value of the map is not.

## The map

One Markdown block, under 500 characters, at most 8 rows, one line each:

```
## Map
- Build, test, run: memory `development-commands`
- Traps before an edit: memory `gotchas`
- What is broken: `codescout box bugs find "<words>"`
- What was decided and why: `codescout box knowledge/adr`
- Anything else to record: `codescout box add`
```

- **Memory rows.** A fixed list of topics, in this order, when the topic exists: `development-commands`, `gotchas`, `architecture`, `conventions`, `domain-glossary`, `project-overview`. Other topics are one row: `N more topics: memory(action="list")`.
- **Box rows.** One row for each question, not for each collection: `issues` is "what is broken", `adr` is "what was decided and why", `constitution` is "the rules a hook enforces", `runtime` is "what is open". When several collections carry one template (eight ledgers here are `issues`), the row names the collection called `bugs` for `issues` and `adr` for `adr`, or the first by address, and the rest are one row: `N more collections: codescout box`. A collection with no template and every stream is in that row too. (My call.)
- **Project row.** Entry points and the build command, from the project files.
- **Last row, always:** `codescout box add`.
- When the rows do not fit, the order above decides what stays, and the last line says how many rows are left out and that `codescout box` shows them.

## Calls made by the author

- The map is rendered in any mode for the focused project. Only the write flow of onboarding stays as it is for a workspace, so the workspace prompt and its synthesis stay. This leaves two flows until workspace mode is redesigned.
- The model is not asked. Onboarding writes the recommended option when it needs no URL and no key, and leaves the built-in default otherwise. It reports the choice and the line to change in one sentence. The repository-name elicitation stays as it is.
- The `onboarding` and `activate` responses carry the map, because the instructions are fixed for the conversation.
- The `onboarding` memory stays as the marker that a project is onboarded (`project_hints` reads it). The version and refresh machinery goes, with `refresh_prompt` and `force`, because no prompt is generated any more.
- The find test runs in a plugin-free profile. The companion's SessionStart hook already shows the root view of the boxes before the first step, so with it on "no onboarding" is not a clean arm, and with it off the result is not normal use. The report says so.
- The generated prompt's `scribe` pointer is dropped, because the static slice has one.

## Open for the operator

Both decisions are made (operator, 2026-12-01, "as you recommend").

1. **The user's prompt and the map.** The map ranks above the user's prompt, held to 500 characters. The prompt overflows to the first response, as a long prompt does today.
2. **`.gitignore`.** Onboarding writes the lines and returns the commit line. The main agent asks the user and commits. It costs one question, and the first box write after it is not refused.
3. **Paid test.** The find test is paid and small. It has its own pre-registration (`docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md`) and its own cap, and it waits for the operator's go on that document.

## Parts

1. `src/map/mod.rs`: `MapSources` (memory lines, box rows, entry points, build command) and a pure `render(&MapSources, budget) -> String`. No trait. The test is on strings.
2. `src/map/gather.rs`: reads memories, box readmes and project files. It reads no box entry. The memory half and the box half are separate functions, so each can be replaced.
3. `ProjectStatus` gets the map. Its segment ranks above or below the user's prompt (open question 1), and it is rendered to a byte budget that is computed after the prompt. The `TRIGGER` comment in `build_project_status_segments` (a second droppable segment makes `MAX_NAMED_DROPS` live) applies.
4. `onboarding`, server part: write the config as in "Calls made by the author"; add the derived-index line and the lock lines to `.gitignore` and return the commit line (open question 2). Use `make_box` in `skeleton.rs`, which the first bare `codescout box` already runs, for the root ledger and the index. It reports each in one line.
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
