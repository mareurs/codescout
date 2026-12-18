# Box verbs read the forms other verbs teach (FR-19) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Seven deterministic repairs of `codescout box` grammar refusals, each answering the call and printing one `note:` line, so an agent's form learned on one verb works on the next.

**Architecture:** One shared `--text` reader in `src/cli/boxes/write.rs` replaces the per-verb readers; JSON readings live in `change_of` and `entry_of`; status aliases are a new collection schema key read in `src/librarian/lifecycle/schema.rs` and resolved in the CLI rewrite layer; verb-slot repairs are one new pre-dispatch step beside `natural::apply` in `moved`. Notes go through the existing `notes` vectors and `with_notes`.

**Tech Stack:** Rust (codescout CLI), `cargo test`, `scripts/gate.sh`.

**Spec:** `docs/superpowers/specs/2026-12-18-box-verbs-one-vocabulary-design.md` (1360540b3). ADR amended in 6b69c0469.

## Global Constraints

- Work in a linked worktree: `git worktree add .worktrees/box-one-vocabulary -b feat/box-one-vocabulary experiments` from `/home/marius/work/claude/codescout`. Never edit the shared checkout. Remove it only with `scripts/worktree-remove.sh`.
- Commit by path (`git commit -- <paths>`), small commits; each message carries `Entry: 2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals` on its own line.
- Exit codes unchanged: 0 done, 2 refused and nothing written, 1 failure after a write.
- Every repair prints exactly one `note:` line in text mode and one `notes` array item under `--json`; each repaired case has a test for the answer, the note and the `--json` `notes`. Each case that stays refused has a test that it still refuses (exit 2, nothing written).
- A note names the form read and the form to use next time, and is shorter than the refusal it replaces.
- Help texts, guides and notes keep teaching one form: `--text <field> -`. No help text learns the repaired forms.
- When two readings fit, refuse as today (anti-goal: never write the wrong field or status).
- `src/cli/boxes/mod.rs` has heavy peer churn: `git merge experiments` into the branch before each task.
- `tests/data/text_fields_cases.json` (shared with the Python box verbs) is not changed: the repairs sit above `text_fields`, in the box CLI.

## Review Focus

1. `--text "<literal>"` followed by a JSON object (`add --title T --text "a body" '{"fields":{…}}'`): the JSON is never a source, so the literal is the body and the JSON is still read. Pinned in Task 1.
2. A lone `--text -` together with a second stdin source (`--text body -` twice, or `--text -` plus a JSON object on stdin): today's stdin-twice refusal still fires (`check_stdin_use`). Pinned in Task 1.
3. A status alias or status word that is also a natural verb of the collection's type (`done` on a `task` collection): the type's natural verb wins (it runs first), and `check` refuses an alias that shadows it. Pinned in Tasks 3 and 5.
4. An entry key or read word that is also a core verb or a collection script verb (`show`, a script `read.py`): core and script win; no rewrite. Pinned in Task 5.
5. An alias map that names an undeclared status, or an alias equal to a declared status: the readme is refused by `parse_schema`, so `check` reports it and writes refuse with the schema error. Pinned in Task 3.

---

### Task 1: One `--text` reader for every verb (goals 1 and 2, flag forms)

**Files:**
- Modify: `src/cli/text_fields.rs` (`TextArg` gains `inline`; new `read_text`)
- Modify: `src/cli/boxes/write.rs` (`text_arg` → `text_arg_for`; call sites in `add_args`, `decision_args`)
- Modify: `src/cli/boxes/write/rewrite.rs` (`rewrite_flags` `--text` arms; remove `lone_dash_text`)
- Modify: `src/cli/boxes/promote.rs` (`parse` `--text` arm), `src/cli/boxes/scratch.rs` (`text_of`, `Scratch::promote` `--text` arm)
- Modify: `src/cli/call.rs` (only the new `inline: false` field)

**Interfaces:**
- Produces: `pub(crate) struct TextArg { field: String, source: String, inline: bool }` — `inline: true` means `source` is the text itself.
- Produces: `pub(crate) fn read_text(arg: &TextArg, stdin: &mut dyn Read) -> Result<String, String>` in `text_fields.rs`: `inline` → `Ok(source.clone())`, else `read_source(&arg.source, stdin)`. Every reader of a `TextArg` (write.rs:680, promote.rs:205, scratch.rs `text_of`, call.rs:330) calls it.
- Produces: `pub(super) fn text_arg_for(args: &[String], i: usize, single: Option<&'static str>, notes: &mut Vec<String>) -> Result<(TextArg, usize), String>` in `write.rs`; the `usize` is how many arguments it consumed (2 or 3).
- Produces: `pub(super) const TEXT_FIELD_NAMES: [&str; 3] = ["body", "reason", "text"];`

`text_arg_for` reads, in this order (`next` = `args[i+2]`; "a source" = present, not starting with `--`, and not `is_json_arg`):
1. `args[i+1]` missing → today's refusal text, unchanged.
2. `next` is a source → two-argument form. If `single` is `Some(s)`, the field is in `TEXT_FIELD_NAMES` and differs from `s` → field becomes `s`, note `` read `--text {field}` as `--text {s}`: `{s}` is the one text of this verb ``. Consumed 3.
3. `single` is `None` → today's refusal, unchanged.
4. `args[i+1] == "-"` → `TextArg { field: s, source: "-", inline: false }`, note `` read `--text -` as `--text {s} -` ``. Consumed 2.
5. `args[i+1]` in `TEXT_FIELD_NAMES` → refuse: `` `--text {v}` has no source; give `--text {s} -` and the text on stdin ``.
6. `Path::new(args[i+1]).exists()` → refuse: `` `--text {v}` could be a file or the text itself; give `--text {s} {v}` to read the file, or `--text {s} -` with the text on stdin ``.
7. Otherwise → `TextArg { field: s, source: v, inline: true }`, note `` read `--text "<clipped v>"` as the {s}; next time: `--text {s} -` with the text on stdin `` (clip with `read::clipped`). Consumed 2.

`single` per call site: `add_args` → `"body"`; `rewrite_flags` `Now` → `"body"` (the field the existing `now` lone-dash arm writes), `Close` → `"reason"`, `Edit` → `None`; `decision_args` → `Some("reason")` when `!supersede` (reaffirm), else `None`; `promote::parse` → `"body"` (its existing "only text of promote is body" note goes: rule 2 covers it); scratch `add` → `"body"`, scratch `close` → `"reason"`, `Scratch::promote` → `None` (its arm only validates).

- [ ] **Step 1: Write the failing tests** in the test module of `src/cli/boxes/write.rs` (unit tests of `text_arg_for`, table-driven):
  - `text_arg_for_reads_a_lone_dash_as_the_one_field`: `["--text","-"]`, `Some("reason")` → `field=="reason"`, `source=="-"`, `!inline`, consumed 2, one note containing ``--text reason -``.
  - `text_arg_for_takes_a_lone_literal_as_the_one_field`: `["--text","probe finished"]` → `inline`, `source=="probe finished"`, note contains `next time: \`--text reason -\``.
  - `text_arg_for_does_not_read_a_json_object_as_a_source`: `["--text","a body","{\"fields\":{}}"]`, `Some("body")` → literal `"a body"`, consumed 2.
  - `text_arg_for_moves_another_text_field_to_the_one_field`: `["--text","body","-"]`, `Some("reason")` → `field=="reason"`, consumed 3, note.
  - `text_arg_for_refuses_a_lone_field_name`: for each of `body`, `reason`, `text` → `Err` containing `has no source`.
  - `text_arg_for_refuses_a_lone_existing_file`: a temp file path → `Err` containing `could be a file or the text itself`.
  - `text_arg_for_without_a_single_field_keeps_todays_refusal`: `["--text","-"]`, `None` → `Err` equal to today's `` `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin) ``.
- [ ] **Step 2: Write the failing end-to-end tests** with the existing helpers of each module:
  - `rewrite.rs`: `close_reads_a_lone_text_dash_as_the_reason` (stdin `"why\n"`, exit 0, entry body/reason holds `why`, stdout has one `note:` line); `close_reads_text_body_dash_as_the_reason`; `close_takes_a_lone_literal_as_the_reason_and_says_so_in_json` (`--json`, `notes` array has 1 item); `now_still_reads_a_lone_dash_as_its_text` (replaces the old lone-dash arm's test, same note text as rule 4).
  - `write.rs`: `add_takes_a_lone_literal_body_and_keeps_the_json_after_it`; `add_with_two_stdin_sources_is_still_refused` (`--text -` and `--text body -` → exit 2, `check_stdin_use` refusal).
  - `scratch.rs`: `scratch_close_reads_text_body_dash_as_the_reason`; `scratch_add_takes_a_lone_literal_body`.
  - `promote.rs`: `promote_reads_a_lone_text_dash_as_the_body`.
- [ ] **Step 3: Run them to see them fail**: `cargo test --lib text_arg_for close_reads_a_lone scratch_close_reads add_takes_a_lone promote_reads_a_lone` → FAIL (function not defined / refused).
- [ ] **Step 4: Implement** `TextArg.inline`, `read_text`, `text_arg_for`, `TEXT_FIELD_NAMES`; switch every call site above; delete `lone_dash_text` and the `Now` lone-dash arm; scratch `text_of` becomes a thin wrapper over `text_arg_for` + `read_text`. Existing tests that pinned a now-repaired refusal (the `--text` arm cases of `close_reads_its_status_and_reason_by_the_grammar_of_add_and_not_the_flags_of_edit`, scratch's "not the field" test) are rewritten to pin the answer and the note; the `["cache","done","--text","probe finished","-"]` case stays refused.
- [ ] **Step 5: Run** `cargo test --lib cli::` → PASS, then `scripts/gate.sh` → green.
- [ ] **Step 6: Commit** the files above.

### Task 2: JSON objects: `close` body, top-level fields and revisit keys (goals 2 JSON and 5)

**Files:**
- Modify: `src/cli/boxes/write/rewrite.rs` (`change_of`, and its caller)
- Modify: `src/cli/boxes/write.rs` (`entry_of`, and its caller)

**Interfaces:**
- Consumes: the collection schema the caller already has, or `load_collection_lenient(root, box_key)` when it has none (`declared: &BTreeSet<String>` = the schema's `fields` keys).
- Produces: `fn change_of(verb: RewriteVerb, obj: &Map<String, Value>, declared: &BTreeSet<String>, notes: &mut Vec<String>) -> Result<Change, Refusal>` and `fn entry_of(obj: &Map<String, Value>, declared: &BTreeSet<String>, notes: &mut Vec<String>) -> Result<AddEntry, Refusal>`.

Readings, before the existing unknown-key refusal:
- `close`: key `body` with no `reason`/`text` → read as `reason`; note `` read `body` as `reason`: `close` takes its text as `reason` ``.
- `edit` and `add`: a top-level key in `declared` → moved under `fields` (refuse if `fields` already holds it); note `` moved `{k}` under `fields` ``. A top-level `revisit_by` / `revisit_when` → moved under `fields` (where `natural::usage` and the `--revisit_*` flags put it); same note. Any other unknown key → today's refusal, unchanged.

- [ ] **Step 1: Write the failing tests**: in `rewrite.rs` `close_reads_a_json_body_as_the_reason`, `edit_moves_a_declared_field_at_the_top_level_under_fields`, `edit_moves_a_top_level_revisit_by_under_fields` (spec example `{"status":"<a blocked status>","revisit_by":"2027-03-17"}` → exit 0, entry has `revisit_by: 2027-03-17`), `edit_still_refuses_an_undeclared_top_level_key`, `edit_refuses_a_field_given_both_at_the_top_and_under_fields`; in `write.rs` `add_moves_a_top_level_revisit_by_under_fields`, `add_moves_a_declared_field_under_fields`, `add_still_refuses_an_undeclared_top_level_key`. Each repaired case also asserts the `--json` `notes` item.
- [ ] **Step 2: Run** `cargo test --lib top_level json_body` → FAIL.
- [ ] **Step 3: Implement** the readings and the new parameters.
- [ ] **Step 4: Run** `cargo test --lib cli::` → PASS; `scripts/gate.sh` → green.
- [ ] **Step 5: Commit.**

### Task 3: The `status_aliases` schema key (goal 7, schema and check)

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs`

**Interfaces:**
- Produces: `pub const KEY_STATUS_ALIASES: &str = "status_aliases";` appended to `SCHEMA_KEYS` (length 30; `files` stays at index 27; update `schema_keys_hold_files_and_collection_readme_keeps_it`).
- Produces: `CollectionSchema.status_aliases: BTreeMap<String, String>` (empty when absent).
- Produces: `pub fn status_named<'a>(&'a self, word: &'a str) -> Option<(&'a str, bool)>` on `CollectionSchema`: the declared status `word` names and whether it was an alias; `None` when it names none.

`parse_schema` refuses, as `SchemaError::Malformed { key: "status_aliases", detail }`: a value that is not a map of string to string; an alias whose target is no declared status; an alias equal to a declared status; an alias equal to a key of `verbs` (the natural verbs of the collection's types). Type files do not take the key (no change to `types.rs` or `TYPE_KEYS`).

Verified before planning: a binary without this key reads a readme that carries it as if the key were absent (`src/librarian/tools/readme_extra_key_tests.rs`), so a readme may carry the map before every installed binary knows it.

- [ ] **Step 1: Write the failing tests** in `schema.rs` tests: `status_aliases_are_read_and_named` (`status_named("done") == Some(("fixed", true))`, `status_named("fixed") == Some(("fixed", false))`, `status_named("x") == None`); `an_alias_to_an_undeclared_status_is_refused`; `an_alias_that_shadows_a_declared_status_is_refused`; `an_alias_that_shadows_a_natural_verb_is_refused` (a `type: task` readme with alias `done: …`); `status_aliases_must_be_a_map_of_strings`; `collection_readme_keeps_status_aliases` (`collection_readme` round-trip).
- [ ] **Step 2: Run** `cargo test --lib lifecycle::schema` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --lib lifecycle::` → PASS; `scripts/gate.sh` → green.
- [ ] **Step 5: Commit.**

### Task 4: `close` and `edit --status` read an alias (goal 7, writes)

**Files:**
- Modify: `src/cli/boxes/write/rewrite.rs`

**Interfaces:**
- Consumes: `CollectionSchema::status_named` (Task 3).
- Produces: `fn aliased_status(root: &Path, box_key: &str, word: &str) -> Option<String>` in `rewrite.rs`: loads the schema with `load_collection_lenient`, returns the target when `status_named` says it is an alias, else `None`.

The CLI swaps the status word for its target before it calls the core (`box_close_with`, `box_set_with_tags` stay unchanged) and pushes the note `` read the status `{alias}` as `{target}` (an alias box `{box}` declares) ``. A word that is neither a status nor an alias reaches the core unchanged, so today's refusal, which lists the statuses, stays.

- [ ] **Step 1: Write the failing tests**: `close_reads_a_declared_alias_as_its_status` (readme `status_aliases: {done: fixed}`, `close <e> done` → exit 0, entry status `fixed`, one note, `--json` `notes`); `edit_status_reads_a_declared_alias`; `close_with_no_alias_map_still_refuses_and_lists_the_statuses`.
- [ ] **Step 2: Run** `cargo test --lib alias` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --lib cli::` → PASS; `scripts/gate.sh` → green.
- [ ] **Step 5: Commit.**

### Task 5: The verb slot: a status word, an entry key or a read word (goals 3 and 4)

**Files:**
- Create: `src/cli/boxes/verb_slot.rs`
- Modify: `src/cli/boxes/mod.rs` (`moved`; `mod verb_slot;`)
- Modify: `src/cli/boxes/scratch.rs` (`run_in`, before the `VERBS` check)

**Interfaces:**
- Consumes: `natural::Reading`, `core::is_core`, `names::aim`, the script verbs `names` lists for a collection (`names::Verb`), `load_collection_lenient`, `CollectionSchema::status_named` (Task 3).
- Produces: `pub(super) fn apply(args: BoxArgs, root: &Path) -> (BoxArgs, Option<natural::Reading>)` in `verb_slot.rs`; `pub(super) const READ_WORDS: [&str; 4] = ["read", "get", "view", "cat"];` and `pub(super) const README_WORDS: [&str; 2] = ["readme", "--readme"];` shared with `scratch.rs`.

In `moved`, call `verb_slot::apply` right after `natural::apply` and only when that returned no reading. `apply` leaves the call as it came when: `root_form`; no key or no verb; `core::is_core(verb)`; the key is not one collection (`names::aim` is not `Aim::Collection`); the collection has a script verb named `verb`. Otherwise, in order:
1. `verb` is a terminal status or an alias of one (`status_named`), and the first non-`--json` argument is a word that is no flag and no JSON object → `close <that word> <status> <rest>`; note `` read `{verb}` as `close {entry} {status}` ``. The entry is not looked up here: `close` refuses a missing or closed entry as today.
2. `verb` in `READ_WORDS` with an entry argument → `show <entry> <rest>`; note `` read `{verb}` as `show` ``.
3. `verb` in `README_WORDS` → the key-only call (verb `None`, no args); note `` read `{verb}` as `codescout box {key}` ``.
4. `verb` is the key of an entry of the collection, archived included (`load_collection_lenient`, exact key, no title match) → `show {verb} <rest>`; note `` read `{verb}` as `show {verb}` ``.

`scratch.rs` `run_in`: before the `VERBS` check, apply 1 for `done`/`dropped`, 2, 3 (the scratch box's own `list` view) and 4 (an entry key of the session's scratch box) the same way, with the same notes.

- [ ] **Step 1: Write the failing tests** in `verb_slot.rs` (unit, on `BoxArgs` as `natural.rs` tests build them) and in `mod.rs` tests (end-to-end):
  - `a_terminal_status_as_the_verb_becomes_close`; `an_alias_as_the_verb_becomes_close_with_its_status`; `a_non_terminal_status_as_the_verb_is_left_alone`.
  - `an_entry_key_as_the_verb_becomes_show`; `an_archived_entry_key_as_the_verb_becomes_show`; `a_read_word_becomes_show`; `readme_as_the_verb_prints_the_collection_view` (stdout equals the key-only call's, plus the note).
  - `a_core_verb_is_never_rewritten`; `a_collection_script_of_the_same_name_wins` (script `read.py` and a status-named script `fixed.py`); `a_natural_verb_of_the_type_wins_over_the_verb_slot` (`done` on a `task` collection keeps today's natural reading).
  - `scratch_done_as_the_verb_closes_the_entry`; `scratch_entry_key_as_the_verb_shows_it`.
  - Each repaired case asserts one `note:` line and the `--json` `notes` item, and that the usage row records the core verb (`close` / `show`), as the `fix` tests in `natural.rs` pin.
- [ ] **Step 2: Run** `cargo test --lib verb_slot scratch_done scratch_entry_key` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --lib cli::` → PASS; `scripts/gate.sh` → green.
- [ ] **Step 5: Commit.**

### Task 6: `promote` takes the source's kind (goal 6)

**Files:**
- Modify: `src/cli/boxes/promote.rs` (`target_planned`)

The kind is chosen in this order: `--kind`; else `source.kind` when the target's `entry_kinds` declares it (note `` took the kind `{kind}` of the source entry ``); else `schema.default_kind()`; else today's refusal, unchanged. The note joins the `notes` that `target_planned` already collects.

- [ ] **Step 1: Write the failing tests**: `promote_takes_the_source_kind_the_target_declares` (target with kinds `[lesson, note]`, source kind `lesson`, no `--kind` → exit 0, target entry kind `lesson`, one note, `--json` `notes`); `promote_without_kind_still_refuses_when_the_target_lacks_the_source_kind`; `an_explicit_kind_wins_over_the_source_kind`.
- [ ] **Step 2: Run** `cargo test --lib promote_takes promote_without_kind an_explicit_kind` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --lib cli::` → PASS; `scripts/gate.sh` → green.
- [ ] **Step 5: Commit.**

### Task 7: Close the loop: ADR text, the first alias map, the re-measure entry

**Files:**
- Modify: `docs/boxes/knowledge/adr/2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it.md` (through `codescout box knowledge/adr edit`)
- Modify (the consumer repository the spec's "Decided with the operator" names): that collection's `readme.md`
- Modify: FR-19 in `quality/frictions` (through `codescout box quality/frictions now`)

- [ ] **Step 1:** Edit the ADR's "Still refused, and why" paragraph so it lists only: a flag the verb has not in a write; a lone `--text` value that is a field name or an existing file; a kind-less `add` in a ledger of several kinds; a status that is neither declared nor an alias; an unknown verb name. Commit the line `edit` prints.
- [ ] **Step 2:** After the branch is merged into `experiments` and the binary is installed, add to that consumer collection's readme the frontmatter key `status_aliases: {done: fixed, wontfix: dropped, mitigated: accepted}` (operator decision, 2026-12-18). Run `codescout box <that collection> check` → no findings. Commit by path in that repository.
- [ ] **Step 3:** `codescout box quality/frictions now 2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals --text body -` with: the merge commit, the date of the re-measure (7 days after the merge), and the FR-19 query to run again on the same 22 projects.
- [ ] **Step 4:** `scripts/gate.sh` → green on the branch before the merge. Merge into `experiments` locally (no push, no cherry-pick to `master`).
