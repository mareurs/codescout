# Box readme served once: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A box readme body may hold 3000 bytes, an open prints it once per session, and a box inherits the `##` sections of its template instead of copying them.

**Architecture:** One new module, `src/cli/boxes/readme.rs`, owns the measure (what an open prints), the budget line, the once-per-session decision and the composition. `open.rs` and `check.rs` call it. The session ledger `box-<id>` (`GuideLedger`) records the printed readmes, and the `post_compact` handler re-arms them through a new `GuideLedger::sibling`. One section splitter lives beside `entry_template` in `src/librarian/lifecycle/write.rs`.

**Tech Stack:** Rust (the `codescout` crate), `sha2` (already a dependency), `GuideLedger` (`src/tools/guide_ledger.rs`).

**Spec:** `docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md` (approved 2026-11-28, commit `aaed448be`). Read it with this plan; the "Design" section holds the rules, this plan holds the names.

## Global Constraints

- Cap `README_BODY_BUDGET` = 3000 bytes; the note and the budget line start at 2700 (90%). Template bodies keep 2000 (`the_issues_readme_body_is_at_most_2000_bytes` stays as it is).
- The measure is the composed readme body: the bytes after the frontmatter, untrimmed, counted in bytes. The open view prints it trimmed.
- Budget line, verbatim: `readme: {bytes} of 3000 bytes. Every open of this box prints these bytes once per session; keep a rule here only if the core or the template does not already say it.`
- Repeat line, verbatim: `readme printed earlier in this session ({bytes} bytes, unchanged); if you have not read it, run codescout box {key} --full.`
- Ledger topic: `box-readme#<project8>/<address key>/<hash8>`; both hashes are the first 8 hex digits of SHA-256 (project: the root path as a string; text: the trimmed printed text). Ledger file: `box-<session id>`.
- No session id, or a Codex root id (`Session::codex_root`), prints in full. `--json` always prints in full.
- Compaction re-arms `box-readme` and `box-core` in the `box-<id>` ledger, under the condition of the existing clear in the `post_compact` handler.
- `## Entry template` is never inherited. The template's intro, its `# {title}` line and its frontmatter are never inherited. Heading match: trimmed, case-insensitive.
- Agent-facing text states the current situation only, with no history (`CLAUDE.md`, "Prompt Surface Consistency"). Every text of this repository is English.
- A threshold in code carries the `// cap-class:` comment of its neighbours (see `README_BODY_BUDGET` in `check.rs`).
- Commit each task by pathspec (`git commit -m "..." -- <paths>`); do not push. End each commit message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Targeted tests: `scripts/with-slot.sh cargo test --lib <filter>`; the gate (`./scripts/gate.sh`) runs once, in Task 10.
- Peer sessions edit `src/cli/boxes/templates.rs`, `new.rs` and the box verbs (self-contained-box design, notice 346). Pull their commits before Tasks 7 and 8.

## Review Focus

Most likely first. Each line has its test in the task named.

1. A box whose own text is under 3000 but whose composed text is over, only because it inherits: `check` must report the finding and say how many bytes came from the template (Task 7).
2. A box made by `box new` from a template given by path: the template cannot be found by name later, so the box must keep a full copy (Task 8).
3. A subagent, a Codex thread, a call with no session id, and a `--json` call: each gets the readme in full or the repeat line as the spec says, never an empty open (Task 2).
4. Two projects with a same-named box and the same text: the second project's first open prints the readme (Task 2). A compaction clears both topics in the right ledger, also with the test override of the hints directory (Task 3).
5. Two opens at the same instant on one session: the ledger file stays valid JSON, and at worst both print (Task 2).

---

### Task 1: The measure, the 3000-byte cap, the budget line and the `check` note

**Files:**
- Create: `src/cli/boxes/readme.rs`
- Modify: `src/cli/boxes/mod.rs` (add `mod readme;`), `src/cli/boxes/check.rs` (the constant, `readme_body_bytes`, `Findings`, `render_text`, `check_with` JSON, five tests), `src/cli/boxes/open.rs` (`readme_body`, `open_box` text path)

**Interfaces:**
- Produces, in `readme.rs`:
  - `pub const README_BODY_BUDGET: usize = 3000;` and `pub const README_NOTE_AT: usize = 2700;` (moved from `check.rs`, same `cap-class` comment)
  - `pub const LESSON: &str` = the sentence after `bytes.` in the budget line
  - `pub struct Served { pub path: String, pub text: String }` (`path` repo-relative, `text` untrimmed)
  - `pub fn served(root: &Path, dir: &str) -> Option<Served>` (the body of `readme_body_bytes` in `check.rs:184`, returning the text too)
  - `pub fn budget_line(bytes: usize) -> Option<String>`: `Some` when `bytes >= README_NOTE_AT`
- `Findings` gains `pub readme_bytes: Option<usize>`.

- [ ] **Step 1: Write the failing tests.** In `check.rs` tests, move the five 2000/2001 tests to 3000/3001 (`a_readme_body_of_3001_bytes_is_a_finding` expects `"readme over budget (1):\n- docs/boxes/l/l/readme.md: the body is 3001 bytes, above the limit of 3000 bytes"`). Add `a_readme_body_of_2700_bytes_is_a_note` (`notes` holds one line naming `2700 of 3000`, `readme_over_budget` is `None`), `a_readme_body_of_2699_bytes_has_no_note`, and `the_json_carries_readme_bytes_and_limit_for_a_box_with_a_readme`. In `open.rs` tests add `the_open_view_prints_the_budget_line_directly_above_the_readme_from_2700_bytes` and `…_prints_no_budget_line_at_2699_bytes`. In `readme.rs` add `budget_line_text_is_the_spec_text`.
- [ ] **Step 2: Run them to see them fail.** `scripts/with-slot.sh cargo test --lib readme_body` and `… budget_line`. Expected: compile errors or failures on the new names.
- [ ] **Step 3: Implement** `readme.rs` as above; `check.rs` calls `readme::served`, sets `readme_over_budget` above `README_BODY_BUDGET`, and adds the note `{path}: the body is {bytes} of 3000 bytes. {LESSON}` to `notes` from 2700 to 3000. `--json` carries `readme_bytes` and `limit` for every box with a readme (`readme_over_budget` keeps its shape). In `open.rs`, `readme_body` becomes `served(..).text.trim()`, and `open_box` pushes `budget_line(bytes)` plus a newline directly above the readme in the text path (first print only is Task 2's concern).
- [ ] **Step 4: Run the filters again; expected PASS.** Then `scripts/with-slot.sh cargo test --lib boxes::check boxes::open boxes::templates`.
- [ ] **Step 5: Commit** `feat(boxes): the readme budget is 3000 bytes, with a budget line from 2700 and a check note` with `-- src/cli/boxes/readme.rs src/cli/boxes/mod.rs src/cli/boxes/check.rs src/cli/boxes/open.rs`.

### Task 2: Print a readme once per session

**Files:**
- Modify: `src/cli/boxes/readme.rs`, `src/cli/boxes/open.rs` (`open_box`, `open_whole_box`), `src/cli/boxes/mod.rs` (the `show` match and the two callers of `open_box`), the three test callers of `open_box` (`write.rs:3567`, `open.rs:1713`, `open.rs:2012`)
- Test: `src/cli/boxes/readme.rs`, `src/cli/boxes/mod.rs`

**Interfaces:**
- Consumes: `Session` and `Session::none()` (`core.rs`); `GuideLedger::load(&str, Option<PathBuf>)` and `insert(String) -> bool` (`insert` returns whether the topic is new).
- Produces, in `readme.rs`:
  - `pub enum Print { Full, Repeat { bytes: usize } }`
  - `pub fn topic(project: &Path, address_key: &str, text: &str) -> String`
  - `pub fn print_once(session: &Session, project: &Path, address_key: &str, text: &str) -> Print`
  - `pub fn repeat_line(key: &str, bytes: usize) -> String`
- `pub fn open_box(root: &Path, key: &str, today: NaiveDate, json: bool, session: &Session, full: bool) -> Result<Outcome>`; `open_whole_box` takes the same two new arguments.

- [ ] **Step 1: Write the failing tests** in `readme.rs`, each with a temp hints directory: `the_first_print_is_full_and_the_second_is_a_repeat`; `a_changed_text_prints_in_full_again`; `no_session_id_and_a_codex_root_print_in_full`; `two_projects_with_the_same_text_do_not_share_a_topic`; `two_threads_inserting_one_topic_leave_a_valid_ledger` (the file parses as JSON afterwards; the outcomes are `Full` or `Repeat`, never a panic). In `open.rs`: `a_repeat_open_prints_the_header_the_hot_view_and_the_repeat_line_and_not_the_readme`; `full_prints_the_readme_and_records_it`; `json_prints_the_readme_on_every_call`; `a_whole_box_open_prints_its_readme_once`. In `mod.rs`: `codescout box <key> --full` opens in full (the verb word `--full` with no arguments after it).
- [ ] **Step 2: Run them; expected FAIL** (`scripts/with-slot.sh cargo test --lib print_once repeat_line full_prints`).
- [ ] **Step 3: Implement.** `print_once` follows `first_box_call` (`core.rs:256`): a Codex root id or no id returns `Full`; otherwise `GuideLedger::load(&format!("box-{id}"), session.hints_dir.clone()).insert(topic)`: new gives `Full`, not new gives `Repeat { bytes: text.len() }`. `open_box` and `open_whole_box` hash the trimmed text and print `repeat_line` in place of the readme and the budget line on `Repeat`; `full` skips the decision but inserts the topic; `json` never calls it. In `mod.rs::show`, add an arm before `(Some(key), Some(verb))`: `(Some(key), Some("--full")) if args.args.is_empty() => open::open_box(root, key, today, json, session, true)`, and pass `session, false` in the `(Some(key), None)` arm. The `moved` rewrite and `usage_input` must not treat `--full` as a script verb; the builder checks both.
- [ ] **Step 4: Run the new tests and `scripts/with-slot.sh cargo test --lib boxes::`; expected PASS.**
- [ ] **Step 5: Commit** `feat(boxes): a box readme is printed once per session; --full prints it again` by pathspec.

### Task 3: A compaction re-arms the readme topics

**Files:**
- Modify: `src/tools/guide_ledger.rs` (new method), `src/tools/config/mod.rs` (the `post_compact` branch, near `led.clear(...)`)
- Test: `src/tools/guide_ledger.rs`, `src/tools/config/tests.rs`

**Interfaces:**
- Produces: `impl GuideLedger { pub fn sibling(&self, name: &str) -> GuideLedger }`: the ledger file `<dir>/<name>.json` in the directory of `self`'s file, loaded as `load` loads it; for a ledger with no file (anonymous), an anonymous ledger.
- Consumes: `GuideLedger::key() -> Option<&str>`, `re_arm(&mut self, topics: &[&str], cause: RearmCause)` (a topic is re-armed when it equals a name or starts with `name#`), `RearmCause::PostCompact`.

- [ ] **Step 1: Write the failing tests.** `guide_ledger.rs`: `a_sibling_loads_the_file_next_to_the_ledger` and `a_sibling_of_an_anonymous_ledger_is_anonymous`. `config/tests.rs`, beside the existing `post_compact` tests: `post_compact_re_arms_the_box_readme_and_card_topics_in_the_box_ledger` (a `box-<id>` file holds `box-core` and `box-readme#aaaa/k/bbbb`; after the call both are gone; use the hints-directory override of `ServerEnv`) and `post_compact_after_a_plain_reconnect_leaves_the_box_ledger_alone` (the ledger answers `kept`).
- [ ] **Step 2: Run; expected FAIL** (`scripts/with-slot.sh cargo test --lib sibling post_compact`).
- [ ] **Step 3: Implement `sibling`**, then in the `else` branch of the handler, after `led.clear(...)`, take `led.key()` and `led.sibling(&format!("box-{id}"))` and call `re_arm(&["box-readme", "box-core"], RearmCause::PostCompact)`. Build the id string before the lock is released so the borrow ends.
- [ ] **Step 4: Run; expected PASS.** Also run `scripts/with-slot.sh cargo test --lib guide_ledger config`.
- [ ] **Step 5: Commit** `feat(guides): a compaction re-arms the box readme and card topics` by pathspec.

### Task 4: The usage row of a box call records the bytes it printed

**Files:**
- Modify: `src/cli/boxes/mod.rs` (`record_box_run`, `box_result`), and the conversion of `record_call` in `src/usage/door.rs` only if the row cannot take the size from the result
- Test: `src/usage/door.rs` (beside `record_run_writes_a_call_row_in_the_roots_database`)

**Interfaces:**
- The `call:box` row has `output_bytes == done.outcome.stdout.len()` (it is 0 or `NULL` today). The builder reads how `record_call` derives `output_bytes` from `Result<Value>` and makes the smallest change.

- [ ] **Step 1: Write the failing test** `a_box_row_records_the_bytes_of_its_stdout`: record a run whose stdout is 1234 bytes and assert the row's `output_bytes` is `Some(1234)`.
- [ ] **Step 2: Run; expected FAIL.** **Step 3: Implement.** **Step 4: Run; expected PASS.**
- [ ] **Step 5: Commit** `feat(usage): a box call row records the bytes it printed`.

### Task 5: The readmes stop repeating what the core says

**Files:**
- Modify: the `readme.md` of each box that says "the entry says why" or the like (find them with `grep -rn "says why" docs/boxes/*/*/readme.md`); no code.

The core already says it: `help close` reads "with the reason (--text reason -, raw text) as its Closed section" (`CORE`, `src/cli/boxes/core.rs`), and the card lists `close <entry> <status> to a terminal status [--text reason -]`. No code changes.

- [ ] **Step 1:** List the matching lines. For each, cut the clause that only says a reason is needed; keep the meaning of the status.
- [ ] **Step 2:** `codescout box <key> check` for each edited box prints no finding and no new note.
- [ ] **Step 3: Commit** `docs(boxes): readmes stop repeating that a terminal status takes a reason` with the edited paths.

### Task 6: One section splitter

**Files:**
- Modify: `src/librarian/lifecycle/write.rs` (`entry_template` and the new function)
- Test: `src/librarian/lifecycle/write/tests.rs`

**Interfaces:**
- Produces: `pub struct Section { pub heading_line: String, pub heading: String, pub text: String }` (`heading_line` is the raw line, `heading` the text after `## `, trimmed, `text` the section from its heading line to just before the next `## ` line, trailing blank lines removed); `pub struct Sections { pub intro: String, pub sections: Vec<Section> }`; `pub fn split_sections(readme_body: &str) -> Sections`. A `## ` line inside a code fence (`FenceState`) does not split; a `###` line stays in its section. `entry_template` returns the body of the section whose `heading_line == TEMPLATE_HEADING`, built from `split_sections`.

- [ ] **Step 1: Write the failing tests:** `split_sections_separates_the_intro_and_the_sections`, `a_fenced_heading_does_not_split`, `a_triple_hash_line_stays_in_its_section`, `crlf_lines_split_like_lf_lines`. The eight existing `entry_template` tests must pass unchanged.
- [ ] **Step 2: Run; expected FAIL** (`scripts/with-slot.sh cargo test --lib split_sections entry_template`). **Step 3: Implement.** **Step 4: Run; expected PASS.**
- [ ] **Step 5: Commit** `refactor(lifecycle): one section splitter, and entry_template uses it`.

### Task 7: A box inherits the sections of its template

**Files:**
- Modify: `src/cli/boxes/readme.rs` (`compose`, `served`), `src/cli/boxes/check.rs`, `src/cli/boxes/open.rs`
- Test: `src/cli/boxes/readme.rs`, `check.rs`

**Interfaces:**
- Consumes: `split_sections`; `templates::load(root: &Path) -> Loaded` (`Loaded.templates: Vec<Template>`, `Template.name`, `Template.body`); `loaded.schema().template_name: Option<String>`.
- Produces: `pub fn compose(box_body: &str, template_body: &str) -> String` and `pub fn served(root: &Path, dir: &str, template: Option<&str>) -> Option<Served>`, where `Served` gains `pub inherited_bytes: usize` and `pub missing_template: Option<String>`.

Rule (the algorithm the signature does not decide): the result is the box body as written, then, for each section of the template in the template's order whose heading (trimmed, lowercase) the box body lacks and which is not `Entry template`, a blank line and that section's `text`. A box section whose heading matches a template section and whose body is empty drops that section: the heading line is removed from the result. With nothing to inherit or drop, the result is the box body byte for byte.

- [ ] **Step 1: Write the failing tests** in `readme.rs`: `a_box_with_no_template_line_is_unchanged`, `a_missing_section_is_appended_in_the_template_order`, `a_box_section_overrides_the_inherited_one`, `headings_match_trimmed_and_case_insensitive`, `an_empty_box_heading_drops_the_inherited_section`, `entry_template_is_never_inherited`, `a_fenced_heading_in_the_template_is_not_a_section`, `a_missing_template_leaves_the_body_as_written_and_names_it`. In `check.rs`: `a_box_over_budget_only_through_inheritance_is_a_finding_that_names_the_inherited_bytes` (Review Focus 1: the text reads `… the body is 3300 bytes (1500 from template issues), above the limit of 3000 bytes …`), `a_missing_template_is_a_note`.
- [ ] **Step 2: Run; expected FAIL.** **Step 3: Implement** `compose`; `served` loads the template by name from `templates::load(root)`; `check.rs` and `open.rs` pass the template name and use `served`. **Step 4: Run `scripts/with-slot.sh cargo test --lib boxes::`; expected PASS.**
- [ ] **Step 5: Commit** `feat(boxes): a box inherits the ## sections of its template` by pathspec.

### Task 8: `box new` writes only what the box adds

**Files:**
- Modify: `src/cli/boxes/new.rs` (`door_input`, line 363 `t.body.replace("{title}", title)`)
- Test: `src/cli/boxes/new.rs`

**Interfaces:**
- Consumes: `Template.origin: Origin` (`Builtin`, `Repo`, `Path`), `split_sections`. 
- Behavior: for a template with `origin` `Builtin` or `Repo`, the body written is the template's intro (with `{title}` replaced) plus its `## Entry template` section, and nothing else. For `Origin::Path` the full body is written, as today.

- [ ] **Step 1: Write the failing tests:** `door_input_of_issues_writes_the_intro_and_the_entry_template_only`, `door_input_of_a_path_template_writes_the_full_body` (Review Focus 2), and `a_new_box_opens_with_the_inherited_sections` (make a box from `issues`, open it, assert `## Statuses` is in the text and not in the file).
- [ ] **Step 2: Run; expected FAIL.** **Step 3: Implement.** **Step 4: Run `scripts/with-slot.sh cargo test --lib boxes::new`; expected PASS.**
- [ ] **Step 5: Commit** `feat(boxes): box new writes the sections the box adds and no copy of the template's`.

### Task 9: Migrate the existing readmes

**Files:**
- Modify: the `readme.md` of `knowledge/adr`, `knowledge/probes`, `quality/probes`, `runtime/probes`, `quality/windows`, `runtime/runtime`, `codescout/recon` (under `docs/boxes/`)
- The script lives in the scratchpad and is not committed (a one-off, not a verb).

- [ ] **Step 1:** Write the script: for each readme with a `template:` line that resolves (`templates::load` names: `adr`, `probes`, `issues`, `runtime`, `worklog`, `sprint`, `constitution`), drop each `##` section whose trimmed text equals the template's section of the same heading, except `Entry template`. Print the sections dropped per box. Dry run first; compare the dropped total with the 8456-byte measure of the design minus the `Entry template` bytes that stay.
- [ ] **Step 2:** Run it for real. For each box, compare the sections of the open view before and after: the same set of sections, byte for byte (order may move; a test of the script prints both sets and checks equality).
- [ ] **Step 3:** `codescout box <key> check` for each box prints no finding; `codescout box <key>` prints each inherited section.
- [ ] **Step 4: Commit** `docs(boxes): seven readmes drop the sections their template holds` with the seven paths.

### Task 10: Integration

- [ ] **Step 1:** `./scripts/gate.sh`; expected exit 0. If a peer commit conflicts in `templates.rs` or `new.rs`, rebase first (shared checkout rules in `docs/RELEASE.md`).
- [ ] **Step 2:** Build the release binary (`./scripts/rb.sh`) and run `/mcp`. Open one box twice in a session: the second open prints the repeat line. Run `workspace(post_compact=true)` after a compaction and open the box: it prints in full.
- [ ] **Step 3:** Post a session-bridge notice that the change is in (title: the change; body: `--full`, the 3000-byte cap, the new `box new` body; refs: the commits).
- [ ] **Step 4:** Seven days after the release, rerun the measure of the design ("Measured on 2026-11-28") and file the result as an entry in `knowledge/horizon` that cites the design. If a step above failed, file a friction in the recon box.

## Self-review

- **Spec coverage:** goal 1 is Task 1; goal 2 is Tasks 2 to 4; goal 3 is Tasks 6 to 9; goal 4 is Task 5 (the core text already holds the reason, so it is a cut and not a change); goal 5 is done (horizon entry `2026-11-28-a-box-audits-itself-it-names-the-text-its-readme-repeats`). The measure of "what would show it is wrong" is Task 4 and Task 10 step 4.
- **Spec calls changed by the scout:** (1) `help close` already says the reason, so goal 4 has no code. (2) The spec's conditional `{title}` substitution in inherited sections is dropped: none of the 7 templates holds a placeholder in a `##` section, so `compose` copies text as written.
- **Type consistency:** `served` gains its `template` argument in Task 7 and `Served` gains two fields; Tasks 1 and 2 call `served(root, dir)` and Task 7 updates those call sites. `open_box` gains `session` and `full` in Task 2; Task 7 does not change that signature.
- **Not scouted:** the exact change for `output_bytes` (Task 4), the `moved` handling of `--full` (Task 2), and whether `cli::call::guide_hints_dir()` equals the server's default directory formula (Task 3, the test override covers the tests).
