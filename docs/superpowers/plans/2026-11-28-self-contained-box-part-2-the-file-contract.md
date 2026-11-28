# The File Contract (self-contained box, part 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection readme can declare which files an entry of a kind must own, which of them stay out of git (hidden, with a committed hash), and which JSON Schema a file must satisfy; `check` enforces it and every status write is refused when the entry breaks it.

**Architecture:** The readme key `files:` is parsed into `CollectionSchema` (`src/librarian/lifecycle/schema.rs`). One new module `src/cli/boxes/contract.rs` holds the whole evaluation (required files, schemas, hashes) as a pure function over a file listing; a second new module `src/cli/boxes/hashes.rs` reads and writes `files/<key>/hidden.sha256` in `sha256sum` format. `check` (through `files::file_report`, so its problems join `Findings.files` and its scope line joins the notes) and the write gate (`write.rs` `file()` before `prepare_hidden`; `write/rewrite.rs` `rewrite` before the status change) both call the evaluation. The Python helper runs a `codescout box` subprocess (`src/cli/py/codescout.py`, `argv = [binary, "box", ...]`), so one gate in the CLI covers it.

**Tech Stack:** Rust; `jsonschema` 0.30 (`Cargo.toml:149`, already a dependency); `sha2` 0.10 (`Cargo.toml:104`).

**Spec:** `docs/superpowers/specs/2026-11-27-self-contained-box-design.md`, sections "The file contract", Goals 3 and 4. Input of the peer session: `albert:4ea59c99` (extended-crawler, `docs/boxes/extraction-eval/`).

## Global Constraints

- Contract names are flat file names: `--attach` copies each file to `files/<key>/<basename>` and refuses a folder (`src/cli/boxes/files.rs`).
- `hidden.sha256` uses the format of `sha256sum` (`<hex>  <path>`), so `sha256sum -c` can check it by hand.
- Schemas are JSON Schema draft 2020-12, validated with the `jsonschema` crate.
- A hidden file absent on this clone is not a finding; `check` states the scope instead, for example `3 hidden files of 2 entries are not on this clone; their hashes were not verified`.
- A hidden file with no line in `hidden.sha256`, or a line with no file in the contract, is a finding.
- A write that puts an entry into a contract status is refused when the entry breaks the contract, on a clone that lacks a hidden file too.
- Scope of the gate in this part: the CLI route (`add`, `edit --status`, `close`, and the Python helper, which runs `[binary, "box", "--project", p, "--json", key, verb]`). The MCP route `memory(box=...)` (`src/tools/memory/intent.rs:430,434`, `boxes::box_set`/`box_close`) and `promote` (`promote.rs:794`) are left to `check`. Ruling: the spec says "every write"; the CLI covers the agent's normal path and one gate is the cheapest correct step; a test pins the gap (Task 5) and a residual is filed.
- IRON LAW of `CLAUDE.md`: one model, lenient, few turns, token economy. No new verb, no new flag: `--attach` and `--hidden` stay the only way to add a file.
- Agent-facing text states the current situation only, with no history.
- Part 1 is merged (`07d65a43e`). Verbs and tests live in `docs/boxes/**/scripts/`.

## Ordering with the peer session

Session `albert:8be1f019` (design `docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md`, approved) changes `src/cli/boxes/{open,check,templates,new,core}.rs`. This plan touches `core.rs` help text (Task 6) and, through `SCHEMA_KEYS`, the template check in `templates.rs:112` (Task 1: a template readme with a `files` key is accepted from then on). Task 4 no longer touches `check.rs`. Start Task 6 only after that session has merged, or rebase onto it first.

## Review Focus

1. A `labelled` entry added with `--attach` of the required files in the same call: the gate must count the planned attachments, or the add is refused forever.
2. `edit --status labelled --attach F` on an entry that already holds the other required file: same rule.
   Also: entries already `labelled` before the readme gained a contract (`check` reports them, no write is gated); a `schema` path that does not exist (a problem naming the path); a hidden file edited after hashing; archived entries (skipped); `edit --status` to the status the entry already has (not gated: nothing changes); a gated write in a linked worktree (the refusal names the main checkout, as `hidden_in_worktree` does, `files.rs:634`).
3. A clone that has the committed `hidden.sha256` but not the hidden files: `check` passes with the scope note; a write into a contract status is refused.
4. A hidden file whose bytes changed after its hash was written: `check` names the file and both hashes' first 12 characters.
5. `expected.json` is both hidden and under `schema`: validated where present, skipped (with the scope note) where absent.

## File Structure

- Modify `src/librarian/lifecycle/schema.rs`: `FileContract`, `CollectionSchema.files`, parsing, errors, `KEY_FILES` in `SCHEMA_KEYS`.
- Create `src/cli/boxes/hashes.rs`: the `hidden.sha256` format.
- Modify `src/cli/boxes/files.rs`: `attach_step` writes the hash lines; `check_sources` reserves the name `hidden.sha256`; `file_report` calls the evaluation.
- Create `src/cli/boxes/contract.rs`: evaluation, shared by `check` and the gate.
- Modify `src/cli/boxes/write.rs` (`file()`), `src/cli/boxes/write/rewrite.rs` (`rewrite`): the gate. `check.rs` is untouched.
- Modify the docs of Task 6.

---

### Task 1: Parse `files:` in the collection readme

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`CollectionSchema` at L153, `SCHEMA_KEYS` at L373, `parse_schema` at L771, `SchemaError`)
- Test: the `tests` module of the same file, and the test of `collection_readme` in `src/librarian/lifecycle/collection/tests.rs`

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
  - Write fresh frontmatter for these tests (the `LEDGER` constant holds `entry_kinds: [friction]` already; a second key is a duplicate).
  - `schema_keys_hold_files_and_collection_readme_keeps_it`: update the count test at L1019 to 26 and assert `collection_readme` (`collection.rs:423-433`) keeps a `files` key.
  - `files_contract_parses`: the readme with `files:\n  case:\n    statuses: [labelled]\n    required: [html_texts.json, expected.json]\n    hidden: [html_texts.json, expected.json]\n    schema:\n      expected.json: scripts/expected.schema.json\n` with `entry_kinds: [case]` and a declared status `labelled`; assert every field.
  - `files_absent_is_empty_map`.
  - Refusals, each a `SchemaError::Malformed { key: "files", .. }` naming the cause: a kind not in `entry_kinds`; a status not declared; a name with `/` or `..` or empty; a `hidden` name not in `required`; a `schema` key not in `required`; a schema path that is absolute or holds `..`; `required` missing or empty.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema lifecycle::collection` → FAIL (no `files` field).
- [ ] **Step 3: Implement** `parse_files(fm, entry_kinds, declared_statuses, &mut errs) -> BTreeMap<String, FileContract>` beside `parse_kind_list`. `parse_schema` ignores unknown keys (`readme_extra_key_tests.rs:1-6`); `SCHEMA_KEYS` is the list that `collection_readme` and the template check enforce, so append `KEY_FILES` at its end.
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
  - `sha256sum_accepts_the_rendered_file`: write two files and their rendered lines into a temp folder, run `sha256sum -c` there, assert exit 0; change one byte, assert exit 1. Names hold no `\` (`sha256sum` escapes such names), so `parse_files` (Task 1) refuses a name with `\`.
  - `parse_refuses_a_line_without_two_spaces_or_with_a_non_hex_digest`, naming the line number.
  - `parse_reads_the_binary_marker`: `sha256sum` writes `<hex> *<name>` in binary mode; accept it (lenient, `sha256sum -c` accepts it).
  - `with_line_replaces_an_existing_name_and_keeps_the_others`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- boxes::hashes` → FAIL.
- [ ] **Step 3: Implement** with `sha2::Sha256`; `BTreeMap` keeps the order stable.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): the hidden.sha256 file format`.

### Task 3: `--attach --hidden` writes the hash line

**Files:**
- Modify: `src/cli/boxes/files.rs` (`attach_step` L1128, `copy_planned` L283, `plan_attach` L414, `check_sources` L207, `committed()` L1164); the two production callers `write.rs:1173` and `write/rewrite.rs:668` need no change (`attach` L270 is `#[cfg(test)]`)
- Test: the existing test modules of those files

**Interfaces:**
- Consumes: Task 2.
- Produces: after a hidden attach of `F` to entry `K`, `files/K/hidden.sha256` holds the line of `F` (digest of the bytes now in `.hidden/K/F`). The line is written in `attach_step` after `copy_planned` succeeds, for every hidden file of the plan, unchanged ones included (a destination with the same bytes skips the copy, `files.rs:291`, so entries attached before this part get their line on the next attach). `hidden.sha256` is pushed into `attached` as a non-hidden file, so `committed()` names it in the commit line.

- [ ] **Step 1: Tests** (use the fixtures of the existing attach tests)
  - `a_hidden_attach_writes_its_hash_line_in_files_k`.
  - `a_second_hidden_attach_keeps_the_first_line`; a file with other bytes is still refused by `plan_attach` (`files.rs:441-452`), so no replace case exists.
  - `reattaching_the_same_bytes_writes_a_missing_hash_line`.
  - `an_unhidden_attach_writes_no_hash_line`.
  - `attaching_a_file_named_hidden_sha256_is_refused` (`check_sources`, one line saying the name is reserved).
  - `the_commit_line_names_hidden_sha256`.
- [ ] **Step 2: Run** the new tests → FAIL.
- [ ] **Step 3: Implement** in `attach_step`, so both callers get it from one place. `copy_planned` reports what it wrote and has no restore, so the plan does not promise one: the hash file is written after the copies succeed.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib -- boxes::files boxes::write` → PASS.
- [ ] **Step 5: Commit** `feat(box): add --hidden commits the hash of each hidden file`.

### Task 4: The evaluation and `check`

**Files:**
- Create: `src/cli/boxes/contract.rs`
- Modify: `src/cli/boxes/files.rs` (`file_report` L1359: it already feeds `Findings.files`, the "file problems of the box"; findings give exit 1, notes do not; `check.rs` stays untouched)
- Test: `contract.rs` tests; `files.rs` tests for `file_report`

**Interfaces:**
- Consumes: Tasks 1 and 2. Entry accessors: `e.meta.entry_kind`, `e.meta.status`, `e.archived` (as at `check.rs:250-252`).
- Produces:
  ```rust
  pub(super) struct Verdict { pub problems: Vec<String>, pub absent_hidden: Vec<String> }
  pub(super) struct PlannedFile { pub name: String, pub hidden: bool, pub bytes: Vec<u8> }
  pub(super) fn evaluate(
      root: &Path, collection_dir: &str, entry_key: Option<&str>,   // None: a new entry, nothing is held yet
      contract: &FileContract, planned: &[PlannedFile],             // planned is empty for check
  ) -> Verdict;
  ```
  `file_report` calls it for each live entry (archived entries are skipped) whose kind has a contract: problems go to `report.findings`, one note for `absent_hidden` goes to `report.notes`.

- [ ] **Step 1: Tests**
  - `a_required_file_missing_is_a_problem_naming_the_path`.
  - `a_hidden_file_is_looked_for_in_hidden_k_and_a_visible_one_in_files_k`.
  - `a_schema_violation_names_the_file_and_the_json_pointer` (`expected.json` is an array of objects needing `name`; one object lacks it).
  - `a_schema_file_that_is_not_json_schema_is_a_problem` and `a_schema_path_that_does_not_exist_is_a_problem_naming_the_path`.
  - `a_file_ref_in_a_schema_is_reported_as_unresolved` (`jsonschema` is built with `default-features = false`, `Cargo.toml:149`; the problem text says so).
  - `a_hash_mismatch_names_the_file_and_the_first_12_hex_of_both`.
  - `a_hidden_file_with_no_hash_line_is_a_problem` and `a_hash_line_with_no_file_in_the_contract_is_a_problem`.
  - `an_absent_hidden_file_is_no_problem_and_is_counted_in_absent_hidden`; a present hidden file still validates.
  - `an_entry_whose_status_is_not_in_statuses_is_not_checked`; empty `statuses` checks every status.
  - `an_archived_entry_is_not_checked`.
  - `planned_files_count_as_present_and_are_hashed_from_their_bytes`.
  - In `files.rs`: `check_reports_one_finding_per_broken_entry_and_exits_1`, `check_notes_the_hidden_files_it_could_not_verify` (`3 hidden files of 2 entries are not on this clone; their hashes were not verified`), `a_hidden_sha256_file_is_not_reported_as_an_unknown_file`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- boxes::contract boxes::files` → FAIL.
- [ ] **Step 3: Implement** `evaluate` as a function over the folder listing; a hidden file that is not on this clone is counted in `absent_hidden` and not validated.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): check enforces the file contract`.

### Task 5: The write gate

**Files:**
- Modify: `src/cli/boxes/write.rs` (`file()`), `src/cli/boxes/write/rewrite.rs` (`rewrite` L531; verbs `edit --status`, `close`)
- Test: both test modules, and `tests/cli_box.rs`

**Interfaces:**
- Consumes: Task 4 `evaluate` with `planned` set to the attachments of the call, and `entry_key: None` for a new entry (the key comes from the door's answer, `write.rs:1129-1136`; the existing pre-flight uses the stand-in `files::ANY_KEY` for the same reason).
- Produces: `gate_status(...) -> Result<(), Refusal>` in `contract.rs`. The `Refusal` is raised before anything is written and names the entry, the status and each problem. For an absent hidden file the line is `<name> is not on this clone: a status that claims the input is complete is set where the input is`. In a linked worktree it names the main checkout, as `hidden_in_worktree` does (`files.rs:634`).

Call sites: in `add`, the function `file()` (`write.rs:1039-1046`), after `plan` is built and before `prepare_hidden`, with the kind and status resolved as the door resolves them (the one declared kind, `boxes.rs:245`; `initial_status`). In `rewrite` (`rewrite.rs:571-579`), before the status change; there the key is known, so a gated write also runs `check_destinations` first, so that a copy cannot fail after the status moved (today the copy follows the change, `rewrite.rs:763-772`).

The gate runs when the status after the write is in the contract's `statuses` (or `statuses` is empty) and the kind has a contract: `add` (the status given or `initial_status`), `edit --status`, `close` to a terminal status the contract lists. A write that does not change the status of an entry already in a contract status (a body edit, or `edit --status` to the same status) is not gated; `check` reports it.

- [ ] **Step 1: Tests**
  - `add_with_status_labelled_and_no_files_is_refused_and_writes_nothing`.
  - `add_with_status_labelled_and_attach_of_all_required_files_lands` (Review Focus 1).
  - `edit_status_labelled_counts_the_files_the_entry_holds_plus_the_attach` (Review Focus 2).
  - `close_to_a_listed_terminal_status_is_gated`.
  - `a_clone_without_the_hidden_file_is_refused_with_the_not_on_this_clone_line` (Review Focus 3).
  - `an_add_in_a_status_outside_the_contract_is_not_gated`.
  - `a_refused_write_leaves_the_entry_the_hash_file_and_gitignore_as_they_were`.
  - `a_copy_that_would_fail_after_a_gated_write_is_stopped_before_the_status_moves`.
  - `the_mcp_route_is_not_gated_in_this_part` (pins the scope ruling of Global Constraints).
  - `the_real_binary_refuses_a_labelled_edit_through_a_verb_script`, in `tests/cli_box.rs`: a verb script calls `box.edit(key, status='labelled')` (pattern at `cli_box.rs:1092-1096`). A fake `codescout` cannot fail here; `tests/test_py_helper_module.py:876` already covers the replay of a refusal.
  - Fixtures: `box_k` (`write.rs:2438`) declares open/blocked/done only; add a readme helper that declares `labelled` and a `files:` contract.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- boxes::write` and `scripts/with-slot.sh cargo test --test cli_box -- labelled` → FAIL.
- [ ] **Step 3: Implement** `gate_status` once and call it from the two sites above.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(box): a status write is refused when the entry breaks the file contract`.

### Task 6: Text and notice

**Files:**
- Modify: `src/cli/boxes/core.rs` (one clause each in the `add` and `edit` summaries, L34 and L54; the card is capped at 1150 bytes, `core.rs:472`, and every agent reads it, so `CARD` stays as it is), `.codescout/harness.md` (the block), `src/main.rs` clap help if it names `--hidden`; the skeleton root index stays under its 2200-byte cap.

- [ ] **Step 1: Test** `the_add_and_edit_summaries_name_the_file_contract`; the card cap test stays green.
- [ ] **Step 2: Implement** one short block in `harness.md`: the `files:` YAML of the spec, the rule "a `labelled` entry must have its files", and the check by hand `cd <collection>/.hidden/<key> && sha256sum -c ../../files/<key>/hidden.sha256` (the lines hold bare names). Name the pattern (a schema of required files, as in JSON Schema `required`) and state only where codescout differs.
- [ ] **Step 3: Run** `./scripts/gate.sh` once, here, at integration (worktree rule of `CLAUDE.md`).
- [ ] **Step 4: Commit** `docs(box): the file contract`.
- [ ] **Step 5: Notice** `post_notice` to the live session in `extended-crawler` (the peer `albert:4ea59c99` was not live on 2026-11-28) with the YAML shape and the order of work; it may then declare `files:` in `live-cases` and attach `expected.json` with `--hidden`. File a residual: the MCP route (`memory(box=...)`) and `promote` are not gated.

## Self-review

- Spec coverage: `files:` keys (Task 1); `hidden.sha256` and `--attach --hidden` writes (Tasks 2, 3); check rules including the absent-hidden scope line and the two finding kinds (Task 4); write refusals for `add`, `edit --status`, helper, `close` (Task 5); docs (Task 6). The spec lines on `jsonschema` and flat names are in Global Constraints and Tasks 1 and 4.
- Out of the plan, as in the spec: new field types, cross-collection checks, a store that moves hidden files between machines. Narrowed from the spec ("every write"): the MCP route and `promote` (Global Constraints, ruling).
- Reviewed by an Opus reviewer on 2026-11-28 (12 findings, all applied).
