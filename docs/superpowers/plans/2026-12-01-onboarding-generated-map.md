# Onboarding as a generated map: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Codescout renders a project map at activation and carries it in the persistent part of the server instructions; onboarding shrinks to what cannot be computed.

**Architecture:** A pure `render(&MapSources, budget)` in a new `src/map/` module turns memories, box collections and project files into at most 8 rows and 500 characters. `ProjectStatus` carries the text, and `build_project_status_segments` emits it as a persistent segment that ranks above the user's prompt. The `onboarding` tool keeps a server part (safe config, `.gitignore` lines) and an agent part that writes two memories.

**Tech Stack:** Rust, `cargo nextest`, `tempfile` for filesystem tests.

**Spec:** `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`. Evidence: `docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md` (two pilots: no gain in finding facts, N already 8 of 9; one unread signal on where a write goes). The script `scripts/evals/onboarding-map-find-test/make_map.py` is the reference rendering; the Rust must give the same text for the same tree.

## Global Constraints

- The map is at most **500 characters** and at most **8 rows**, one line each, in this order: memory rows, box rows, project row, last row `codescout box add`.
- Memory rows come from the fixed list `development-commands`, `gotchas`, `architecture`, `conventions`, `domain-glossary`, `project-overview`, in this order, and only for a topic that exists. Other topics are one row: `N more topics: memory(action="list")`.
- Box rows are one per question. `issues` template -> the collection called `bugs`, else the first by address; `adr` template -> the collection called `adr`. The rest are one row `N more collections: codescout box`.
- The instructions channel is cut at **2048** characters (`CLIENT_INSTRUCTIONS_CHAR_LIMIT`), safety margin 48 (`CHANNEL_SAFETY_MARGIN`), static slice cap 1900 (`STATIC_SLICE_CHAR_BUDGET`). The map ranks **above** the user's prompt; the prompt overflows to the first response.
- Onboarding writes a model choice only when it needs no URL and no key. It never writes a hosted choice nobody made.
- `.gitignore` gets the derived-index line `/.codescout/derived.db*` and the lock lines. Onboarding returns the commit line. The main agent asks the user and commits.
- Agent-facing text states the current situation only, with no history. Repository text is English.
- Commit by the shared-checkout sequence (stage, `git diff --cached`, then `git commit -m ... -- <paths>`, in separate calls). Run `./scripts/gate.sh` once at the end; targeted tests per task.
- A peer session changes the box read path (`1df022c70`). Before Task 2, ask it through `session-bridge:coordinating-sessions` which functions of `src/cli/boxes/open.rs` stay.

## Review Focus

- A repository with **no boxes and no memories**: the map still renders (last row only) and is not an empty heading.
- A repository with **hundreds of collections**: the "N more collections" row holds and the text stays under 500 characters.
- A **user prompt of 5,800 bytes**: the map stays in the persistent channel; the prompt overflows. A prompt that fits keeps both.
- A **memory topic named like a template row** or with non-ASCII characters: the row is not broken.
- **Re-running onboarding** on an onboarded project writes nothing twice (config, `.gitignore`).
- A **linked worktree**: `gather` reads the root it is given, so the map shows the worktree's own checked-out boxes and memories (not the main checkout's).

---

### Task 1: The pure renderer

**Files:**
- Create: `src/map/mod.rs`
- Modify: `src/lib.rs` (declare `pub mod map;`)
- Test: inline `#[cfg(test)] mod tests` in `src/map/mod.rs`

**Interfaces:**
- Produces: `pub const MAP_BUDGET: usize = 500;` `pub const MAP_MAX_ROWS: usize = 8;`
  `pub struct BoxRow { pub address: String, pub key: String, pub template: Option<String> }` (`key` is the last path part, for example `bugs`)
  `pub struct MapSources { pub memories: Vec<String>, pub boxes: Vec<BoxRow>, pub entry_points: Option<String> }`
  `pub fn render(src: &MapSources) -> String`

- [ ] **Step 1: Write failing tests** in `src/map/mod.rs`: `renders_the_reference_text_for_this_repository_shape` (memories `development-commands`, `gotchas`; boxes `quality/bugs`, `knowledge/adr` (template `adr`), `quality/frictions`, 37 others; expect exactly the text `make_map.py` prints for that tree, ending in `- 37 more collections: codescout box`), `memory_rows_follow_the_fixed_order`, `unknown_topics_collapse_into_one_row`, `an_empty_repository_renders_only_the_last_row`, `text_never_exceeds_500_characters_and_8_rows` (200 boxes, 30 memories), `row_text_is_one_line_each`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout map::` and confirm FAIL (module missing).
- [ ] **Step 3: Implement** `render` as a pure function. It builds the rows in the order of the constraint, then takes at most `MAP_MAX_ROWS`; when the text exceeds `MAP_BUDGET` it drops box rows from the end and keeps the `N more` row accurate. The header line is `Project map (read before searching):` as in `make_map.py`.
- [ ] **Step 4: Run** the same command and confirm PASS.
- [ ] **Step 5: Commit** `feat(map): the pure renderer of the project map`.

### Task 2: The gatherer

**Files:**
- Create: `src/map/gather.rs`
- Modify: `src/map/mod.rs` (`pub mod gather;`), `src/cli/boxes/open.rs` (`collections` and `CollectionLine` become `pub(crate)` if the peer session keeps them)
- Test: `src/map/gather.rs` inline, with `tempfile`

**Interfaces:**
- Consumes: `MapSources`, `BoxRow` (Task 1); `collections(root: &Path, today: NaiveDate) -> Vec<CollectionLine>` in `src/cli/boxes/open.rs` (`CollectionLine` has `key`, `address`, `title`, `summary`).
- Produces: `pub fn gather(root: &Path) -> MapSources` (never fails: an unreadable source is an empty list)

- [ ] **Step 1: Scout** (reconnaissance skill): read `collections` and `CollectionLine`, and find where a readme's `template:` key is parsed (`src/cli/boxes/readme.rs`). The design left open where the template is stored.
- [ ] **Step 2: Write failing tests**: `gathers_memory_topics_from_the_memories_dir`, `gathers_collections_with_their_template`, `a_folder_without_a_readme_is_no_collection`, `a_repository_with_no_boxes_gives_empty_sources`, `an_unreadable_memories_dir_gives_no_memories`.
- [ ] **Step 3: Implement** `gather`. Memories: `crate::memory::MemoryStore::from_dir_readonly(root/.codescout/memories).list()`. Boxes: map each `CollectionLine` to a `BoxRow`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test -p codescout map::gather` and confirm PASS.
- [ ] **Step 5: Commit** `feat(map): gather memories and box collections for the map`.

### Task 3: The persistent segment

**Files:**
- Modify: `src/prompts/mod.rs` (`ProjectStatus`, `StatusPriority`, `build_project_status_segments`, the `TRIGGER` comment), `src/agent/mod.rs:2199` (`Agent::project_status`)
- Test: `src/prompts/mod.rs` `mod tests`; `src/agent/mod.rs` tests

**Interfaces:**
- Consumes: `crate::map::gather::gather`, `crate::map::render`.
- Produces: `ProjectStatus.map: Option<String>`; `StatusPriority::Map` (declared after `UserAuthored`, before `Anchor`, so it is dropped after the prompt is, and never lands in the response block).

- [ ] **Step 1: Write failing tests**: `the_map_is_in_the_persistent_segments`, `a_5800_byte_prompt_overflows_and_the_map_stays`, `a_prompt_that_fits_keeps_both`, `the_whole_instructions_text_stays_under_2048_characters_with_a_map`, and in `src/agent/mod.rs` `project_status_carries_the_map`.
- [ ] **Step 2: Run** the new tests and confirm FAIL.
- [ ] **Step 3: Implement.** `ProjectStatus` gets `map: Option<String>`. `project_status` fills it in the `spawn_blocking` of Phase 2 with `render(&gather(&project_root))`. `build_project_status_segments` pushes a segment `label: "map"`, `priority: StatusPriority::Map`, text `"\n\n{map}\n"`, before the custom-instructions segment. `persistent_status_segments` keeps it (it filters only `Substitutable`). Update the `TRIGGER` comment: two droppable persistent segments now exist, so `MAX_NAMED_DROPS` can bind; make the probe row `the_trim_note_caps_the_names_it_lists` citable per that comment.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test -p codescout prompts:: agent::` and confirm PASS.
- [ ] **Step 5: Commit** `feat(prompts): the project map is a persistent status segment above the user's prompt`.

### Task 4: Onboarding, server part

**Files:**
- Modify: `src/tools/onboarding.rs` (`perform_full_onboarding`, which now uses `model_options.first()`), `src/cli/boxes/skeleton.rs` (reuse `make_box`)
- Test: `src/tools/onboarding.rs` tests

**Interfaces:**
- Produces: `fn safe_embed_choice(options: &[ModelOption]) -> Option<ModelOption>` (the recommended option, only when it needs no URL and no key); `fn ensure_gitignore_lines(root: &Path) -> Option<String>` (returns the commit line when it changed the file, and does not commit). There is no `ensure_root_ledger`: the first bare `codescout box` after the `.gitignore` line is committed makes the ledger.

- [ ] **Step 1: Scout:** read `perform_full_onboarding` and `src/hardware.rs` `model_options_for_hardware`; confirm which `ModelOption` fields say "needs a URL or key".
- [ ] **Step 2: Write failing tests**: `a_hosted_option_is_never_chosen`, `the_recommended_local_option_is_chosen`, `no_safe_option_leaves_the_default_and_says_which_line_to_change`, `gitignore_lines_are_added_once`, `onboarding_twice_changes_nothing_the_second_time`, `the_first_box_write_after_onboarding_is_not_refused` (in a fresh repository).
- [ ] **Step 3: Implement** the three functions. Config writes use the existing writer; the response reports the model choice and the commit line in one sentence each.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test -p codescout tools::onboarding` and confirm PASS.
- [ ] **Step 5: Commit** `feat(onboarding): write a safe config, and the gitignore lines`.

### Task 5: Onboarding, agent part, and the removal

**Files:**
- Modify: `src/prompts/source.md` (the `onboarding_prompt` and `server_instructions` slices), `src/prompts/builders.rs`, `src/tools/onboarding.rs` (`handle_already_onboarded`, `ONBOARDING_VERSION`), `.codescout/system-prompt.md` only if it names removed things
- Delete: the parts of `src/prompts/memory-templates.md` that only the single-project slice used. `src/prompts/workspace_onboarding_prompt.md` stays, because the workspace flow is out of scope.
- Test: `src/prompts/mod.rs` `redesign_invariants`, `src/tools/onboarding.rs` tests

**Interfaces:**
- Consumes: Task 3's map in the instructions.
- Produces: an `onboarding_prompt` that tells the agent to write only `development-commands` and `gotchas`, each with a first prose line that says what the topic answers; `handle_already_onboarded` returns one line.

- [ ] **Step 1: Scout:** find every reader of `onboarding_version` in `project.toml` and of `refresh_prompt` and `force` (`references`); list them in the task's commit message.
- [ ] **Step 2: Write failing tests**: `the_onboarding_prompt_names_only_two_memories`, `the_onboarding_prompt_has_no_subagent_step`, `already_onboarded_returns_one_line`, `the_prompt_surfaces_name_the_same_tools` (the four surfaces from the project rules), and a test that the old refresh parameters are not in the tool schema.
- [ ] **Step 3: Implement.** The slice asks the agent to write the two memories and to ask the user the open questions itself (the repository name stays as it is). Remove the version and refresh machinery and its prompt text. Update `src/prompts/README.md`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test -p codescout prompts:: tools::onboarding` and confirm PASS.
- [ ] **Step 5: Commit** `refactor(onboarding): the agent writes two memories; the version and refresh machinery goes`.

### Task 6: Integration and records

**Files:**
- Modify: `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md` (status, the open decisions closed), `docs/conventions/what-codescout-owes-an-agent.md` (onboarding rules), memory `onboarding`
- Test: the gate

- [ ] **Step 1: Run** `./scripts/gate.sh` once, in the leased `target/`, and confirm it passes.
- [ ] **Step 2: Run** the server in this repository and read its instructions: confirm the map is present and the whole text is under 2048 characters (the first lines of the `initialize` response).
- [ ] **Step 3: Update** the design status, the conventions document and the `onboarding` memory; record the unread signal (write-box choice) as an entry in the frictions or horizon box with a pointer to the pre-registration.
- [ ] **Step 4: Commit** `docs(onboarding): close the generated-map design`.
- [ ] **Step 5: Report** to the operator what usage.db shows after a week: whether new sessions open the boxes and memories named in the map.

## Execution notes

Controller rulings made during execution (the code is the authority where it differs from the task text above):

- R1: the render format follows `scripts/evals/onboarding-map-find-test/make_map.py`.
- R2: `StatusPriority::Map` overflows to the response block like `UserAuthored`.
- R3: memory rows are capped at 3; the rest fold into one `N more topics` row.
- R4: the project row drops before the box rows.
- R5: memory topics are the top-level `*.md` stems of `.codescout/memories/` only.
- R6: boxes come from `collection_addresses` + `parse_schema`; no entry is read; ended collections are dropped.
- R7: `gather` reads the root it is given, so a linked worktree reads its own boxes.
- R8: `render` keeps the fixed 500-character budget, for parity with `make_map.py`.
- R9: the map's memory rows come from the merged `memories` list of `Agent::project_status`.
- R10: the ledger step is removed from onboarding (it deadlocked on the write lock, mutated the process environment, and a later onboarding never made it); the first bare `codescout box` makes it.
- R11: the derived line is `guard::IGNORE_LINE`, written exactly; an option with a url is never chosen.
- R12: the workspace onboarding prompt is untouched; the bug it carries (it names the removed `force` parameter) is filed in the bugs box.
