# The File Contract (self-contained box, part 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection readme can declare which files an entry of a kind must own, which of them stay out of git (hidden, with a committed hash), and which JSON Schema a file must satisfy; `check` enforces it and every status write is refused when the entry breaks it.

**Architecture:** The readme key `files:` is parsed into `CollectionSchema` (`src/librarian/lifecycle/schema.rs`). One new module `src/cli/boxes/contract.rs` holds the whole evaluation (required files, schemas, hashes) as a pure function over a file listing; a second new module `src/cli/boxes/hashes.rs` reads and writes `files/<key>/hidden.sha256` in `sha256sum` format. `check` (`check.rs`, beside `file_report`) and the write gate (`write.rs` `add`, `write/rewrite.rs` `rewrite`) both call the evaluation. The Python helper runs a `codescout box` subprocess (`src/cli/py/codescout.py`, `argv = [binary, "box", ...]`), so one gate in the CLI covers it.

**Tech Stack:** Rust; `jsonschema` 0.30 (`Cargo.toml:149`, already a dependency); `sha2` 0.10 (`Cargo.toml:104`).

**Spec:** `docs/superpowers/specs/2026-11-27-self-contained-box-design.md`, sections "The file contract", Goals 3 and 4. Input of the peer session: `albert:4ea59c99` (extended-crawler, `docs/boxes/extraction-eval/`).

## Global Constraints

- Contract names are flat file names: `--attach` copies each file to `files/<key>/<basename>` and refuses a folder (`src/cli/boxes/files.rs`).
- `hidden.sha256` uses the format of `sha256sum` (`<hex>  <path>`), so `sha256sum -c` can check it by hand.
- Schemas are JSON Schema draft 2020-12, validated with the `jsonschema` crate.
- A hidden file absent on this clone is not a finding; `check` states the scope instead, for example `3 hidden files of 2 entries are not on this clone; their hashes were not verified`.
- A hidden file with no line in `hidden.sha256`, or a line with no file in the contract, is a finding.
- A write that puts an entry into a contract status is refused when the entry breaks the contract, on a clone that lacks a hidden file too.
- IRON LAW of `CLAUDE.md`: one model, lenient, few turns, token economy. No new verb, no new flag: `--attach` and `--hidden` stay the only way to add a file.
- Agent-facing text states the current situation only, with no history.
- Part 1 is merged (`07d65a43e`). Verbs and tests live in `docs/boxes/**/scripts/`.

## Ordering with the peer session

Session `albert:8be1f019` (design `docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`, approved) changes `src/cli/boxes/{open,check,templates,new,core}.rs`. This plan touches `check.rs` (Task 4) and `core.rs` help text (Task 6). Start Task 4 and Task 6 only after that session has merged, or rebase onto it first. Tasks 1 to 3 touch other files.

## Review Focus

1. A `labelled` entry added with `--attach` of the required files in the same call: the gate must count the planned attachments, or the add is refused forever.
2. `edit --status labelled --attach F` on an entry that already holds the other required file: same rule.
3. A clone that has the committed `hidden.sha256` but not the hidden files: `check` passes with the scope note; a write into a contract status is refused.
4. A hidden file whose bytes changed after its hash was written: `check` names the file and both hashes' first 12 characters.
5. `expected.json` is both hidden and under `schema`: validated where present, skipped (with the scope note) where absent.

## File Structure

- Modify `src/librarian/lifecycle/schema.rs`: `FileContract`, `CollectionSchema.files`, parsing, errors.
- Create `src/cli/boxes/hashes.rs`: the `hidden.sha256` format.
- Modify `src/cli/boxes/files.rs`: `attach` of a hidden file writes its line; `hidden.sha256` is a reserved attach name.
- Create `src/cli/boxes/contract.rs`: evaluation, shared by `check` and the gate.
- Modify `src/cli/boxes/check.rs`, `src/cli/boxes/write.rs`, `src/cli/boxes/write/rewrite.rs`: the callers.
- Modify the docs of Task 6.

---

### Task 1: Parse `files:` in the collection readme

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`CollectionSchema` at L153, `parse_schema` at L771, `SchemaError`)
- Test: the `tests` module of the same file

**Interfaces:**
- Produces:
  ```rust
  pub struct FileContract {
      pub statuses: Vec<String>,                  // empty = every status
      pub required: Vec<String>,
      pub hidden: Vec<String>,                    // subset of required
      pub schema: BTreeMap<String, String>,       // file name -> path relative to the collection folder
  }
  // CollectionSchema gains:
  pub files: BTreeMap<String, FileContract>,      // keyed by entry kind
  ```

- [ ] **Step 1: Write the failing tests** (named, with the spec's exact YAML)
  - `files_contract_parses`: `LEDGER` plus `files:\n  case:\n    statuses: [labelled]\n    required: [html_texts.json, expected.json]\n    hidden: [html_texts.json, expected.json]\n    schema:\n      expected.json: scripts/expected.schema.json\n` with `entry_kinds: [case]` and a declared status `labelled`; assert every field.
  - `files_absent_is_empty_map`.
  - Refusals, each a `SchemaError::Malformed { key: "files", .. }` naming the cause: a kind not in `entry_kinds`; a status not declared; a name with `/` or `..` or empty; a `hidden` name not in `required`; a `schema` key not in `required`; a schema path that is absolute or holds `..`; `required` missing or empty.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib lifecycle::schema -- files` → FAIL (no `files` field).
- [ ] **Step 3: Implement** `parse_files(fm, entry_kinds, declared_statuses, &mut errs) -> BTreeMap<String, FileContract>` beside `parse_kind_list`; add the key to the known-key list if `parse_schema` keeps one (verify by reading how `KEY_*` constants are used; unknown keys must not start to fail).
- [ ] **Step 4: Run** the same filter → PASS; run `cargo test --lib lifecycle` once.
- [ ] **Step 5: Commit** `feat(box): parse the files contract of a collection readme`.

### Task 2: The `hidden.sha256` format

**Files:**
- Create: `src/cli/boxes/hashes.rs` (add `mod hashes;` in `src/cli/boxes/mod.rs`)
- Test: same file

**Interfaces:**
- Produces:
  ```rust
  pub(super) const HASH_FILE: &str = "hidden.sha256";
  pub(super) fn parse(text: &str) -> Result<BTreeMap<String, String>, String>;   // name -> lowercase hex
  pub(super) fn render(lines: &BTreeMap<String, String>) -> String;               // sorted by name, "<hex>  <name>\n"
  pub(super) fn sha256_hex(bytes: &[u8]) -> String;
  pub(super) fn with_line(text: &str, name: &str, hex: &str) -> String;           // replaces or appends one line
  ```

- [ ] **Step 1: Tests**
  - `render_then_parse_round_trips` with two names.
  - `a_line_is_the_sha256sum_format`: `render` of `{"a.json": H}` equals `format!("{H}  a.json\n")`; `sha256_hex(b"abc")` equals `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad`.
  - `parse_refuses_a_line_without_two_spaces_or_with_a_non_hex_digest`, naming the line number.
  - `parse_reads_the_binary_marker`: `sha256sum` writes `<hex> *<name>` in binary mode; accept it (lenient, `sha256sum -c` accepts it).
  - `with_line_replaces_an_existing_name_and_keeps_the_others`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib boxes::hashes` → FAIL.
- [ ] **Step 3: Implement** with `sha2::Sha256`; `BTreeMap` keeps the order stable.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): the hidden.sha256 file format`.

### Task 3: `--attach --hidden` writes the hash line

**Files:**
- Modify: `src/cli/boxes/files.rs` (`attach` L270, `plan_attach` L414, `check_sources` L207), the two callers in `write.rs` (`add`, near L1041) and `write/rewrite.rs` (`rewrite`, near L575)
- Test: the existing test modules of those files

**Interfaces:**
- Consumes: Task 2.
- Produces: after a hidden attach of `F` to entry `K`, `files/K/hidden.sha256` holds the line of `F` (digest of the bytes copied to `.hidden/K/F`). The file is listed among the files the commit line names, like any attachment.

- [ ] **Step 1: Tests** (use the fixtures of the existing attach tests)
  - `a_hidden_attach_writes_its_hash_line_in_files_k`.
  - `a_second_hidden_attach_keeps_the_first_line_and_a_changed_file_replaces_its_line`.
  - `an_unhidden_attach_writes_no_hash_line`.
  - `attaching_a_file_named_hidden_sha256_is_refused` (reserved name, one line saying so).
  - `the_commit_line_names_hidden_sha256`.
- [ ] **Step 2: Run** the new tests → FAIL.
- [ ] **Step 3: Implement** inside `attach`/`copy_planned` so both callers get it from one place; the file `hidden.sha256` is written with the same all-or-none handling as the copies (a refused copy restores it).
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib boxes::files boxes::write` → PASS.
- [ ] **Step 5: Commit** `feat(box): add --hidden commits the hash of each hidden file`.

### Task 4: The evaluation and `check`

**Files:**
- Create: `src/cli/boxes/contract.rs`
- Modify: `src/cli/boxes/check.rs` (`findings` L277, `Findings` L59, `render_text` L404), and read `files.rs::file_report` L1359 for the folder walk to reuse
- Test: `contract.rs` tests; `check.rs` tests module

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces:
  ```rust
  pub(super) struct Verdict { pub problems: Vec<String>, pub absent_hidden: Vec<String> }
  pub(super) fn evaluate(
      root: &Path, collection_dir: &str, entry_key: &str,
      contract: &FileContract, also: &[PlannedFile],      // files about to be attached; empty for check
  ) -> Verdict;
  pub(super) struct PlannedFile { pub name: String, pub hidden: bool, pub bytes: Vec<u8> }
  ```
  `check` adds `Findings.contract: Vec<String>` and a note for `absent_hidden`.

- [ ] **Step 1: Tests**
  - `a_required_file_missing_is_a_problem_naming_the_path`.
  - `a_hidden_file_is_looked_for_in_hidden_k_and_a_visible_one_in_files_k`.
  - `a_schema_violation_names_the_file_and_the_json_pointer` (`expected.json` is an array of objects needing `name`; one object lacks it).
  - `a_schema_file_that_is_not_json_schema_is_a_problem`.
  - `a_hash_mismatch_names_the_file_and_the_first_12_hex_of_both`.
  - `a_hidden_file_with_no_hash_line_is_a_problem` and `a_hash_line_with_no_file_in_the_contract_is_a_problem`.
  - `an_absent_hidden_file_is_no_problem_and_is_counted_in_absent_hidden`; a present hidden file still validates.
  - `an_entry_whose_status_is_not_in_statuses_is_not_checked`; empty `statuses` checks every status.
  - `planned_files_count_as_present_and_are_hashed_from_their_bytes`.
  - In `check.rs`: `check_reports_one_finding_per_broken_entry_and_exits_1`, `check_notes_the_hidden_files_it_could_not_verify` (`3 hidden files of 2 entries are not on this clone; their hashes were not verified`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib boxes::contract boxes::check` → FAIL.
- [ ] **Step 3: Implement** `evaluate` as a pure function over the folder listing; `jsonschema` validation of a file is skipped (counted absent) when the file is hidden and not on this clone. `findings` calls it for each entry whose kind has a contract.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): check enforces the file contract`.

### Task 5: The write gate

**Files:**
- Modify: `src/cli/boxes/write.rs` (`add` L710), `src/cli/boxes/write/rewrite.rs` (`rewrite` L531; verbs `edit --status`, `close`)
- Test: both test modules

**Interfaces:**
- Consumes: Task 4 `evaluate` with `also` set to the planned attachments of the call.
- Produces: a `Refusal` (same type as the other pre-flight refusals) raised before anything is written, naming the entry, the status, and each problem; for an absent hidden file the line `<name> is not on this clone: a status that claims the input is complete is set where the input is`.

The gate runs when the status after the write is in the contract's `statuses` (or `statuses` is empty) and the kind has a contract: `add` (the status given or `initial_status`), `edit --status`, `close` to a terminal status the contract lists. A write that does not change the status of an entry already in a contract status (a body edit) is not gated; `check` reports it.

- [ ] **Step 1: Tests**
  - `add_with_status_labelled_and_no_files_is_refused_and_writes_nothing`.
  - `add_with_status_labelled_and_attach_of_all_required_files_lands` (Review Focus 1).
  - `edit_status_labelled_counts_the_files_the_entry_holds_plus_the_attach` (Review Focus 2).
  - `close_to_a_listed_terminal_status_is_gated`.
  - `a_clone_without_the_hidden_file_is_refused_with_the_not_on_this_clone_line` (Review Focus 3).
  - `an_add_in_a_status_outside_the_contract_is_not_gated`.
  - `a_refused_write_leaves_the_entry_the_hash_file_and_gitignore_as_they_were`.
  - `the_python_helper_add_is_refused_the_same_way` (one test in `src/cli/py/` beside the existing helper tests, fake `codescout` as they do).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib boxes::write` and the helper test → FAIL.
- [ ] **Step 3: Implement** one function `gate_status(...) -> Result<(), Refusal>` in `contract.rs`, called from the two places before `prepare_hidden`'s writes.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): a status write is refused when the entry breaks the file contract`.

### Task 6: Text, template and release notes

**Files:**
- Modify: `src/cli/boxes/core.rs` (usage and help of `add`/`edit`), the box card (`codescout box`), `.codescout/harness.md`, `docs/conventions/` only if a page already covers readme keys, `src/main.rs` clap help if it names `--hidden`; the skeleton root index stays under its 2200-byte cap.

- [ ] **Step 1: Test** `the_box_card_names_the_files_key_and_the_hash_file` (the existing card tests show the pattern) and the skeleton cap test stays green.
- [ ] **Step 2: Implement** one short block: the `files:` YAML of the spec, the rule "a `labelled` entry must have its files", and `sha256sum -c files/<key>/hidden.sha256` from the folder that holds `.hidden/<key>/`. Name the pattern (a schema of required files, as in JSON Schema `required`) and state only where codescout differs.
- [ ] **Step 3: Run** `./scripts/gate.sh` once, here, at integration (worktree rule of `CLAUDE.md`).
- [ ] **Step 4: Commit** `docs(box): the file contract`.
- [ ] **Step 5: Notice** `post_notice` to the peer (`albert:4ea59c99`, or the live session in `extended-crawler`) with the YAML shape and the order of work; the peer may then declare `files:` in `live-cases` and attach `expected.json` with `--hidden`.

## Self-review

- Spec coverage: `files:` keys (Task 1); `hidden.sha256` and `--attach --hidden` writes (Tasks 2, 3); check rules including the absent-hidden scope line and the two finding kinds (Task 4); write refusals for `add`, `edit --status`, helper, `close` (Task 5); docs (Task 6). The spec lines on `jsonschema` and flat names are in Global Constraints and Tasks 1 and 4.
- Out of the plan, as in the spec: new field types, cross-collection checks, a store that moves hidden files between machines.
- Open for the implementer to verify at the bytes: the name of the accessor for an entry's kind, and whether `parse_schema` keeps a known-key list (Task 1 Step 3).
