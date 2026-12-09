---
anchors:
- src/cli/boxes/new.rs#door_input sha256:444caa6f6a543793674ea8727440db525a7945d9903618fb880629a925db2c34
- src/cli/boxes/templates.rs#parse sha256:798679f8f2d3863b573547af3464025f7efda72dc1fe1f35827c39b3a0aebd3b
- src/cli/boxes/root.rs#check_root sha256:0ed6ef8fb2d96c524919f038d9b461c1947b8cf7db8583c9a51a58a676cf3eeb
---

# The default box layout Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make five fixed boxes (`codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`) the default of `codescout box new`, report layout drift as notes, and move this repository's collections into them.

**Architecture:** A built-in template names a default box and collection (`box:`, `collection:` keys of its readme). `box new` resolves a target against them, and writes the filing rule of one of the five boxes as the `summary:` of a box readme it makes (the root view prints a box's `summary:` beside each box of several collections). `box check` at the root adds three notes (never findings). The migration of this repository is `codescout box mv`, one collection per commit; no new verb.

**Tech Stack:** Rust (`src/cli/boxes/`), Markdown templates, `codescout box mv`.

**Spec:** `docs/superpowers/specs/2026-12-09-box-default-layout-design.md`. Read it first; this plan does not repeat its reasons.

## Global Constraints

- Write every repository text in English.
- Work in a worktree (`.worktrees/box-default-layout`, branch `box-default-layout`). Targeted tests: `scripts/with-slot.sh cargo test <name>`. The gate (`./scripts/gate.sh`) runs once, on the rebased branch, at integration (`docs/RELEASE.md`, "Integrating a Branch into a Moving experiments"). Merging into `experiments` needs the operator's word. Nothing is pushed.
- Commit each finished task at once, with explicit pathspecs, and end the message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Agent-facing text (usage text, notes, box readmes, prompts) states the present situation only, with no history, and is short (Iron Law 4). A refusal names the exact command that fixes it.
- A write that understood something other than the literal words says so in one line (Iron Law 6).
- Fixed addresses that must not move: `runtime/runtime` (root ledger), `constitution/constitution` (`src/librarian/tools/constitution_check.rs:64`).
- The five filing rules, verbatim (the `summary:` frontmatter key of each box readme; one line):
  - `codescout`: `A codescout skill, hook or tool writes it, or it measures codescout tool use.`
  - `quality`: `A defect or a gap that someone found: something is wrong or missing.`
  - `knowledge`: `Read to learn what is true or what was decided.`
  - `runtime`: `Read to decide what to do next; the root ledger lives here.`
  - `knowledge-log`: `The log of one work stream, kept as history.`
- Default targets of the built-in templates: `adr` → `knowledge/adr`; `issues` → `quality/bugs`; `laws` → `knowledge/laws`; `residuals` → `runtime/residuals`; `worklog` → box `knowledge-log`, no default collection (a name is required). `constitution`, `runtime`, `scratch`: none.

## Review Focus

1. `box new adr foo` (a name, no slash) makes `knowledge/foo`; `box new adr foo/foo` and every explicit address still make what they named. (Task 3)
2. A template folder of the repository (`.codescout/box/templates/adr/`) that replaces a built-in one and has no `box:` line keeps today's grammar: a bare name makes `<name>/<name>`. (Tasks 2, 3)
3. A second `box new issues` when `quality/bugs` exists is refused and writes nothing. (Task 3)
4. The layout notes never change the exit code, and never name `runtime/runtime` or `constitution/constitution` as a repeated name. (Task 4)
5. A box readme gets a `summary:` (the filing rule) only when `box new` makes the box and its key is one of the five; a project's own box (`notes`) gets today's readme, with no `summary:`. (Task 1)

---

### Task 1: The five boxes and their filing rules

**Files:**
- Create: `src/cli/boxes/layout.rs`
- Modify: `src/cli/boxes/mod.rs` (declare the module), `src/cli/boxes/new.rs` (`box_door_input`, L495-506)
- Test: unit tests in `src/cli/boxes/layout.rs` and in `new.rs`'s `tests` module

**Interfaces:**
- Produces: `pub const DEFAULT_BOXES: [(&str, &str); 5]` (box key, filing rule; the table of Global Constraints, in the order `codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`) and `pub fn filing_rule(box_key: &str) -> Option<&'static str>`.
- Consumes: `box_door_input(box_key: &str) -> (String, String, Value)` of `new.rs`, which builds the readme of a box that is missing (its body today is the heading only).

- [ ] **Step 1: Write the failing tests**
  - `layout::tests::the_five_boxes_have_one_rule_each`: `DEFAULT_BOXES.len() == 5`; `filing_rule("quality") == Some("A defect or a gap that someone found: something is wrong or missing.")`; `filing_rule("notes") == None`.
  - `new::tests::a_new_box_named_knowledge_gets_its_rule_as_the_summary`: make `knowledge/adr` from the built-in `adr` in a temp repository; `parse_box_readme` of `docs/boxes/knowledge/readme.md` gives `summary == Some(<the knowledge rule>)`, and the body is `# Knowledge\n`.
  - `new::tests::a_new_box_named_notes_gets_no_summary`: make `notes/log`; the box readme of `notes` has `summary == None` and the body `# Notes\n`.
  - `new::tests::the_door_input_of_a_box_with_a_rule_carries_it_as_extra_summary`: `box_door_input("quality")` has `extra.summary` equal to the quality rule; `box_door_input("work")` has no `extra.summary`.
  - `layout::tests::every_rule_text_is_pinned`: all five `filing_rule(..)` values equal the texts of Global Constraints.
- [ ] **Step 2: Run them; expect FAIL** (`scripts/with-slot.sh cargo test --lib layout::tests new::tests::a_new_box`).
- [ ] **Step 3: Implement** `layout.rs` and the change of `box_door_input`: when `filing_rule(box_key)` is `Some`, the door input carries `"summary": <rule>` in `extra` (the door accepts that one key for a box readme and refuses a value that is not one line); the body stays the heading only.
- [ ] **Step 4: Run them; expect PASS.**
- [ ] **Step 5: Commit** `feat(box): the five default boxes and their filing rules`.

### Task 2: Templates name a default box and collection

**Files:**
- Modify: `src/cli/boxes/templates.rs` (`Template` L59-78, `parse` L90-144, `builtin` L234-249), the readmes `src/cli/boxes/templates/{adr,issues,laws,residuals,worklog}/readme.md`, `src/cli/boxes/new.rs` (`list`, L92-174)
- Test: unit tests in `templates.rs`

**Interfaces:**
- Produces: `Template.default_box: Option<String>` and `Template.default_collection: Option<String>`; readme keys `box` and `collection` (plain keys, as `Key::parse` reads them); `collection` without `box` is refused with `` `collection` needs `box`: name the box too ``. Both keys are removed from `extra`, so a collection made from the template does not spell them.
- Consumes: `take_singleton` (L191-197) as the pattern.

- [ ] **Step 1: Write the failing tests**
  - `a_template_may_name_a_default_box_and_collection`: a readme with `box: knowledge` and `collection: adr` parses; `default_box == Some("knowledge")`, `default_collection == Some("adr")`; `extra` holds neither key.
  - `a_default_collection_without_a_default_box_is_refused`.
  - `a_default_box_that_is_not_a_key_is_refused` (`box: Bad_Name`).
  - `the_built_in_templates_name_their_default_targets`: the table of Global Constraints, for the five templates; `constitution`, `runtime`, `scratch` name none.
  - `the_template_list_shows_the_default_address`: the text list line of `adr` ends with `knowledge/adr`; the JSON object has `"default": "knowledge/adr"`, and no `default` key for `scratch`.
- [ ] **Step 2: Run them; expect FAIL.**
- [ ] **Step 3: Implement** `take_default_target(extra) -> Result<(Option<String>, Option<String>), String>` in `templates.rs`, called in `parse` before the `SCHEMA_KEYS` check; add the keys to the five readmes; show the default in `list`.
- [ ] **Step 4: Run them; expect PASS.**
- [ ] **Step 5: Commit** `feat(box): a template names its default box and collection`.

### Task 3: The grammar of `box new`

**Files:**
- Modify: `src/cli/boxes/new.rs` (`door_input` L367-431, `NEW_USAGE` L72-85, `make_box` L1059-1162)
- Test: unit tests in `new.rs`; integration cases in `tests/cli_box.rs`

**Interfaces:**
- Produces: `fn resolve_target(t: &Template, key: Option<&str>) -> Result<(String, Option<String>), String>`: the target as `door_input` reads it, and a one-line note when a default was applied. Pure; `door_input` and `make_box` both call it. `door_input`'s signature stays.
- Rules (spec, "Mechanism" item 1), for a non-singleton template:
  - key with a slash → the key, no note;
  - key without a slash and `default_box` set → `<default_box>/<key>`, note `the template {name} files in {box}: made {box}/{key}`;
  - no key, `default_box` and `default_collection` set → `<box>/<collection>`, note as above;
  - no key, `default_box` set, no `default_collection` → `Err` naming `codescout box new {name} <name> --title "<title>"`;
  - no `default_box` → today's behaviour exactly.
  A singleton template keeps today's arm.

- [ ] **Step 1: Write the failing tests** (names; the assertions are the rules above)
  - `a_bare_name_goes_to_the_default_box_of_the_template` (`adr` + `foo` → `knowledge/foo`, with the note).
  - `no_key_makes_the_default_address` (`issues` → `quality/bugs`; `adr` → `knowledge/adr`).
  - `an_explicit_address_always_wins` (`adr` + `notes/log` → `notes/log`, no note).
  - `worklog_without_a_name_is_refused_with_the_command` and `worklog_with_a_name_goes_to_knowledge_log`.
  - `a_template_without_a_default_keeps_the_old_grammar` (a repository template `adr` with no `box:` + `foo` → `foo/foo`).
  - `a_second_issues_box_is_refused_and_writes_nothing` (Review Focus 3).
  - `box_new_help_states_the_grammar`: `NEW_USAGE` holds the line `a name with no slash is the collection, in the template's default box`.
  - `tests/cli_box.rs`: `box_new_adr_makes_knowledge_adr_and_says_so` (stdout holds the one-line note and the commit line).
- [ ] **Step 2: Run them; expect FAIL.**
- [ ] **Step 3: Implement** `resolve_target`; call it in `door_input`'s non-singleton arm; push its note into the notes of `Made`; update `NEW_USAGE` (short, present tense).
- [ ] **Step 4: Run them; expect PASS.**
- [ ] **Step 5: Commit** `feat(box): box new files in the default box of its template`.

### Task 4: Three layout notes in the root check

**Files:**
- Modify: `src/cli/boxes/layout.rs`, `src/cli/boxes/root.rs` (`check_root`, L428-465; `Addendum.notes` in `check.rs` L555-575), `src/cli/boxes/open.rs` (`first_sentence`, L871: make it `pub(super)`)
- Test: unit tests in `layout.rs`

**Interfaces:**
- Produces: `pub fn layout_notes(root: &Path) -> Vec<String>`; `check_root` appends them, as lines, to `Addendum.notes` after the candidates, and adds the JSON key `layout_notes` (array of strings). They never make the exit code `1`.
- The notes (one line each, naming the addresses and the command that fixes it):
  1. a collection whose name equals its box name, except `runtime/runtime` and `constitution/constitution`: `{address} repeats its box name; move it: codescout box mv {address} <box>/<name>`;
  2. a collection named `recon`, `hygiene`, `pika` or `prompt-hamsa` in a box other than `codescout`: `... codescout box mv {address} codescout/{name}`;
  3. two or more collections whose first sentence of the readme (`first_sentence`) is the same and not empty: one note listing them: `{a}, {b} carry the same summary; edit the readme of each`.

- [ ] **Step 1: Write the failing tests**
  - `a_repeated_box_name_is_a_note_but_not_the_root_ledger` (`bugs/bugs` noted; `runtime/runtime` and `constitution/constitution` not).
  - `a_skill_collection_outside_codescout_is_a_note_with_its_mv_command` and `the_same_collection_in_codescout_is_not`.
  - `two_collections_with_one_summary_are_one_note`.
  - `layout_notes_do_not_change_the_exit_code`: `check_root` on a temp repository with all three drifts returns exit `0` and prints the three lines.
  - `the_json_object_has_layout_notes`.
- [ ] **Step 2: Run them; expect FAIL.**
- [ ] **Step 3: Implement** `layout_notes` over `collection_addresses(root)` and each readme's first sentence; wire it into `check_root`.
- [ ] **Step 4: Run them; expect PASS.**
- [ ] **Step 5: Commit** `feat(box): box check notes the layout drift`.

### Task 5: Prompt surfaces and the spec status

**Files:**
- Modify: `src/prompts/*.md` and `.codescout/system-prompt.md` (only where they name an address that this plan changes: `codescout/tool-usage-patterns`, `harnesses/harnesses`, `carbon-migration/carbon-migration`, `copilot-frictions/copilot`, `opencode/opencode`), `.codescout/harness.md` (one line: the five boxes and where their rules are), the spec (`Status:` line)
- Test: the prompt-surface checks of `src/prompts/README.md`

- [ ] **Step 1: Find the hits**: `grep -rn "tool-usage-patterns\|harnesses/harnesses\|carbon-migration/carbon-migration\|copilot-frictions\|opencode/opencode" src/prompts .codescout/system-prompt.md .codescout/harness.md`; list file:line in the task report.
- [ ] **Step 2: Edit each hit** to the new address (Task 6 moves), present tense; add the harness line: `The five boxes (codescout, quality, knowledge, runtime, knowledge-log) each state in their readme what they take.` Keep the first paragraph of `harness.md` unchanged (a test pins it to fit the root view).
- [ ] **Step 3: Run the prompt-surface tests** named in `src/prompts/README.md`; expect PASS.
- [ ] **Step 4: Set the spec status** to `Status: binary built; the codescout migration is Task 6 of the plan.`
- [ ] **Step 5: Commit** `docs(box): the prompt surfaces name the default layout`.

### Task 6: Migrate this repository with `box mv` (operational; after Tasks 1-5 are merged)

**Files:** `docs/boxes/**` and the citations `box mv` rewrites; `docs/boxes/{codescout,quality,knowledge,runtime,knowledge-log}/readme.md` (the rule lines).

**Interfaces:** `codescout box mv <from> <to> [--apply]` (dry run by default; `--apply` writes and prints the commit line; it refuses an existing destination and a dirty path it writes).

- [ ] **Step 1: Tell the peers.** Post a notice (`session-bridge:coordinating-sessions`) that addresses of five collections change, and ask `codescout-c4` whether its moves are finished. Do not start before it answers or the checkout is quiet.
- [ ] **Step 2: Write the five rules** as the `summary:` key of the frontmatter of the five existing box readmes (the texts of Global Constraints; one line each). Commit. Then `codescout box` shows each rule beside its box.
- [ ] **Step 3: Batch 1, no gate.** For each of these, dry run, read the list, `--apply`, run the printed commit line, then `codescout box check` (no finding): `codescout/tool-usage-patterns` → `codescout/tool-usage-patterns`; `copilot-frictions/copilot` → `quality/copilot`; `opencode/opencode` → `quality/opencode`.
- [ ] **Step 4: Gate on the operator.** Show the operator the five border placements (`provenance-subsystem`, `horizon`, `carbon-migration`, `albert-feedback`, `harnesses`) and wait for the word.
- [ ] **Step 5: Batch 2, after the word.** `harnesses/harnesses` → `knowledge/harnesses`; `carbon-migration/carbon-migration` → `runtime/carbon-migration`; same routine as Step 3.
- [ ] **Step 6: Verify.** `codescout box` lists 5 boxes and 41 collections; `codescout box check` prints no finding and no layout note; `grep -rn` of the old addresses over tracked markdown, `src/prompts` and `.codescout` finds none outside `docs/boxes/**/archive` and research history; then `codescout box` bare names `copilot`, `opencode`, `harnesses` still resolve.
- [ ] **Step 7: Close the loop.** Close the plan's entry in `runtime/runtime` (if one exists), and file in `knowledge/horizon` the follow-ups the spec leaves open: the folds, and the layout plans of claude-plugins, MRV-poc and overseer.
