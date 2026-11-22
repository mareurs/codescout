---
id: '5379792719ebb51b'
kind: plan
status: draft
title: Default box (build steps 1, 2, 3 and 5 of the default box spec) Implementation Plan
---

# Default box (build steps 1, 2, 3 and 5) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The root box gets entries in the singleton ledger `runtime`: key-less `codescout box <verb>` acts on it, plain `codescout box` is a short view that routes to every box, the root `check` reports box candidates by topic, and a root verb `measure` files the numbers of the 30-day experiment.

**Architecture:** One new module, `src/cli/boxes/root.rs`, owns what is root-only: the fixed key `ROOT_LEDGER`, the reserved words, the rewrite of a key-less call into a call on `runtime` (`root_form`), the box candidates and the root `check`. `open_root` (`src/cli/boxes/open.rs`) is rewritten to the short view; `read.rs` gains a cross-box `find_all`. The ledger itself is an ordinary collection made from a built-in template, so the lifecycle layer, the doc door and part 2's write verbs are reused unchanged.

**Tech Stack:** Rust (`src/cli/boxes/`, `src/librarian/lifecycle/`), clap derive, one Python root verb with pytest, Markdown readmes.

**Spec:** `docs/superpowers/specs/2026-11-22-default-box-design.md` (D1 to D5, D7, and the `system-prompt.md` line of D6). Read it before any task.

**Runs after** box core part 2 (`docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, branch `feat/box-core-part-2-20261121`) is on `experiments`. Every task uses its `add`, its `DocDoor` and its `core::WRITES`. Not in this plan: build step 4 (`promote --field`, the `end` refusal text) goes into the `promote` and `end` plan; step 6 is in `codescout-companion`; step 7 waits for the batched-commits design.

## Recon (read 2026-11-22 at `experiments` `172f69565` and `feat/box-core-part-2-20261121` `bc309427b`)

1. **`RESERVED_KEYS` has two homes.** On `experiments` it is in `src/cli/boxes/new.rs:22` (moved by `1e35fbe76`); on part 2 it is still in `src/cli/boxes/core.rs:118`. After the merge it lives in one of them. Task 2 extends it wherever it is.
2. **clap refuses a hyphen word in the verb slot.** `codescout box frobnicate --foo bar` prints `error: unexpected argument '--foo' found`. `BoxArgs.verb` (`src/cli/boxes/mod.rs`) has no `allow_hyphen_values`; only `args` has it. So `codescout box add --title T` cannot parse today. The spec (D2) did not foresee this; Task 2 fixes it and pins the old forms.
3. **The first word is always a key.** `codescout box frobnicate` answers `NOT SHOWN — no collection "frobnicate" has a readme in docs/trackers/ledgers, streams or temp; …`.
4. **Part 2's `add` input** (`write::add(root, key, args, json, stdin, reason)`, `add_args` in `src/cli/boxes/write.rs`): flags `--title`, `--kind`, `--status`, `--text <field> <source>`, `--encoded`, one inline JSON object starting with `{`, or JSON on stdin. Declared fields go in the JSON key `fields`. `--project` after the key is refused (`project_flag`).
5. **Writes are refused in a linked worktree** (`linked_worktree`, part 2). A live run of a write must use a throwaway repository with an isolated `LIBRARIAN_DB`, as the `promote` and `end` plan does.
6. **Entry fields:** `EntryMeta.fields: BTreeMap<String, Value>` (`src/librarian/lifecycle/entry.rs:65`) holds every declared field, so `topics` and `not_a_box` are read from there. `EntryMeta` also has a built-in `tags`, which this plan does not use (spec D4).
7. **Script lookup:** `names::scripts_dir(root, box_key)` gives `.codescout/scripts/` for `None` and `.codescout/scripts/<key>/` for `Some(key)` (`src/cli/boxes/names.rs:52`). `run_verb_with` loads the collection `key` and finds the script through `names::script(root, Some(key), verb)`.
8. **The root view** is `open_root(root, exe, today, json)` (`src/cli/boxes/open.rs:383`); today it prints `harness.md` whole. `hot_view(loaded, today)` (`src/librarian/lifecycle/hot_view.rs:103`) ranks and caps by `hot_cap`.
9. **Schema keys:** `SCHEMA_KEYS: [&str; 13]` (`src/librarian/lifecycle/schema.rs:175`); `parse_hot_cap` (`schema.rs:382`) is the model for a new integer key. `BACKWARD_LABELS: [&str; 2] = ["Promoted from", "Supersedes"]` (`src/librarian/lifecycle/relations.rs:39`).
10. **Built-in templates:** `templates::builtin()` includes `templates/worklog.md` by `include_str!` (`src/cli/boxes/templates.rs:183`). A template header takes `lifetime`, `singleton`, `summary`, then schema keys.
11. **Key space:** `src/cli/boxes/templates` is not excluded on `experiments`; the exclude exists on `feat/bugs-box-phase-1-20261122` only (`.codescout/key-space.toml`, its line 56). Without it the file `runtime.md` takes the key `runtime`, which the ledger takes too.

## Global Constraints

- The root ledger key is `runtime`, at `docs/trackers/ledgers/runtime/`. No configuration names another key.
- Every refusal is one line: `NOT DONE — <reason>; <remedy>` (or `NOT SHOWN — …` for a view).
- The core card stays within its 800 bytes; key-less teaching goes in `ROOT_HELP` and `.codescout/system-prompt.md`.
- The root text view is at most 4,000 bytes (`ROOT_VIEW_CAP`), the core card not counted; `--json` is not capped.
- No mechanism creates a box, closes, moves or deletes an entry. `check` reports only.
- `codescout box <key> …`, where `<key>` is a live collection and not a reserved word, keeps its meaning.
- The grouping field is `topics` (list). `tags` is never declared.
- Agent-facing text states the current situation only (`src/prompts/README.md`).
- Commits: by pathspec in the shared checkout (`docs/conventions/shared-checkout-commit-sequence.md`); in a linked worktree, targeted tests per commit and `./scripts/gate.sh` once at integration (`docs/RELEASE.md`).

## Review Focus

1. **A live collection whose key is now reserved** (a box named `list`, `find`, `add`, made before this change or by a raw `doc create`): `codescout box list` is the root verb, and the root `check` must name that collection as unreachable with a remedy (rename). Pinned in Task 5.
2. **Flags around a key-less verb:** `codescout box add --json --title T`, `codescout box --project D add --title T`, `codescout box add --project D` (refused with the remedy), and the old `codescout box frictions --json` and `codescout box --help` unchanged. Pinned in Task 2.
3. **A repository with no `runtime` ledger** (any other repository, a fresh clone): the root view still opens and names `codescout box new runtime`; a key-less write refuses with that remedy. Pinned in Tasks 2 and 4.
4. **Topics in odd shapes:** a string in place of a list, an empty list, `"Gate-Lanes "` beside `"gate-lanes"`. Counting trims and lowercases; a non-list or empty value counts as no topic and `check` names the entry. Pinned in Task 3.
5. **A root view with long text:** a 3,000-byte first paragraph of `harness.md`, readmes with no sentence, 200-character first sentences, 20 boxes. The view stays within the cap by clipping each part, and says how many lines it hid. Pinned in Task 4.

---

### Task 1: The `runtime` template, the key `candidate_min`, and the box in this repository

**Files:**
- Create: `src/cli/boxes/templates/runtime.md`
- Modify: `src/cli/boxes/templates.rs` (`builtin`), `src/librarian/lifecycle/schema.rs` (key, `SCHEMA_KEYS`, `CollectionSchema`, parse), `.codescout/key-space.toml` (exclude `src/cli/boxes/templates`, only if the merge did not bring it)
- Create (by the command, not by hand): `docs/trackers/ledgers/runtime/readme.md`
- Test: `src/cli/boxes/templates.rs` tests, `src/librarian/lifecycle/schema.rs` tests, `tests/cli_box.rs`

**Interfaces:**
- Produces: `pub const KEY_CANDIDATE_MIN: &str = "candidate_min";` in `schema.rs`; `SCHEMA_KEYS: [&str; 14]`; `CollectionSchema.candidate_min: Option<u32>`; the built-in template named `runtime`.

The template file, header and readme, with exactly the schema of spec D4:

- header: `lifetime: ledger`, `singleton: true`, `summary: the root box's own entries: what has no other box; never ends`.
- `entry_kinds`: `note`, `question`, `idea`, `lesson`, `residual`, `script`, `decision`, `measurement`.
- `fields`: `topics` `{type: list}`, `source` `{type: scalar}`, `not_a_box` `{type: scalar}`.
- `statuses`: `open: open`, `blocked: blocked`, `done: terminal`, `promoted: terminal`, `dropped: terminal`; `initial_status: open`; `key_style: dated`; `hot_cap: 12`; `stale_after: 30d`; `candidate_min: 5`; `commit: new-entries`.
- body: a first sentence that says what the box is for (the root view prints it); the four one-line rules of spec D4; `## How an entry ends` as in `worklog.md`; `## Entry template` with `**What:**`, `**Why it matters:**`, `**Next step:**`.

- [ ] **Step 1: Write the failing tests**
  - `templates::tests::the_runtime_template_is_built_in_and_parses`: `builtin()` holds a template named `runtime` with `singleton == true`, lifetime ledger, and its schema has `fields["topics"] == FieldType::List`, no field named `tags`, `candidate_min == Some(5)`, and the statuses `promoted` and `dropped` terminal.
  - `schema::tests::candidate_min_parses_and_refuses_bad_values`: `candidate_min: 3` gives `Some(3)`; `0`, `-1`, `"five"` each give a `SchemaError::Malformed` with key `candidate_min`; absent gives `None`.
  - `cli_box::box_new_runtime_makes_the_root_ledger` (in a temporary repository): `codescout box new runtime --title Runtime` exits 0, writes `docs/trackers/ledgers/runtime/readme.md`, and `codescout box runtime check` exits 0.

- [ ] **Step 2: Run them and see them fail**
  Run: `scripts/with-slot.sh cargo test --lib -- templates::tests::the_runtime_template_is_built_in_and_parses schema::tests::candidate_min_parses_and_refuses_bad_values` and `scripts/with-slot.sh cargo test --test cli_box box_new_runtime_makes_the_root_ledger`
  Expected: FAIL (no template `runtime`; unknown key `candidate_min`).

- [ ] **Step 3: Implement** the key as `parse_hot_cap` does (an integer of at least 1); add it to `SCHEMA_KEYS` after `KEY_TEMPLATE`; add the template file and its `include_str!` to `builtin()`. Check `.codescout/key-space.toml`: when `src/cli/boxes/templates` is not under `exclude`, add it with the comment the bugs-box branch uses.

- [ ] **Step 4: Run the tests and see them pass** (the commands of Step 2). Also run `codescout key-gate` and expect no new key problem.

- [ ] **Step 5: Make the box in this repository.** Run `codescout box new runtime --title Runtime` in the main checkout (not in a worktree). Expected: the readme is written and the command prints the commit line.

- [ ] **Step 6: Commit** the code, the tests, the template and the new readme, by pathspec: `feat(box): the built-in runtime template and the readme key candidate_min; the root ledger runtime of this repository`.

### Task 2: Key-less verbs act on the root

**Files:**
- Create: `src/cli/boxes/root.rs`
- Modify: `src/cli/boxes/mod.rs` (`BoxArgs`, `pub mod root;`, the dispatch in `run` and `evaluate_in`, `usage_input`), `src/cli/boxes/names.rs` (`scripts_dir`), the file that holds `RESERVED_KEYS` after the merge (see Recon 1), `src/cli/boxes/new.rs` (refusal of a reserved key)
- Test: `src/cli/boxes/root.rs` tests, `tests/cli_box.rs`

**Interfaces:**
- Consumes: part 2's `core::CORE`, `core::is_core`, `write::add`.
- Produces:
  - `pub const ROOT_LEDGER: &str = "runtime";` in `root.rs`.
  - `pub fn is_reserved_key(word: &str) -> bool` in `root.rs`: true for `RESERVED_KEYS` and for every `core::CORE` name. It reads `CORE`, so a later core verb is reserved with no edit.
  - `pub fn root_form(args: BoxArgs, root: &Path) -> BoxArgs` in `root.rs`: when `args.key` is a reserved core name or the stem of a root script (`names::script(root, None, word)`), it returns the call moved one place: `key = Some(ROOT_LEDGER)`, `verb = Some(<that word>)`, `args = [<old verb if any>] + old args`, `root_form = true`. Otherwise it returns `args` unchanged. `help` and `new` are not moved.
  - `BoxArgs.root_form: bool`, `#[arg(skip)]`.
  - `names::scripts_dir(root, Some(ROOT_LEDGER))` returns `.codescout/scripts/`.

- [ ] **Step 1: Write the failing tests** (`tests/cli_box.rs`, each in a temporary repository with the `runtime` ledger unless it says otherwise)
  - `keyless_add_files_an_entry_in_runtime`: `codescout box add --title "Lock wait" --kind question` exits 0; one new file under `docs/trackers/ledgers/runtime/`.
  - `runtime_add_is_the_same_write`: `codescout box runtime add --title "X" --kind note` exits 0 into the same folder.
  - `keyless_add_takes_json_and_a_trailing_json_flag`: `codescout box add '{"title":"T","kind":"note","fields":{"topics":["gate"]}}' --json` prints one JSON object with the new key; the entry's frontmatter holds `topics: [gate]`.
  - `the_project_flag_goes_before_the_keyless_verb`: `codescout box --project <dir> add --title T --kind note` exits 0; `codescout box add --project <dir> --title T` exits 2 and its line names `codescout box --project <dir>`.
  - `old_forms_are_unchanged`: `codescout box residuals --json` (fixture box) prints a JSON view; `codescout box --help` exits 0 with the card; `codescout box frobnicate` still answers `NOT SHOWN — no collection "frobnicate" …`.
  - `a_root_script_runs_without_a_key`: `.codescout/scripts/hello.py` printing `hi` runs as `codescout box hello` and prints `hi`.
  - `keyless_without_a_runtime_ledger_names_the_remedy` (no ledger): `codescout box add --title T` exits 2 with a line that contains `codescout box new runtime`.
  - `new_refuses_a_reserved_word_as_key`: `codescout box new worklog list --title X` exits 2 and its line names the word as reserved.
  - `the_usage_row_key_is_null_for_the_keyless_form`: after `codescout box add …` the newest `call:box` row has `input.key == null`; after `codescout box runtime add …`, `"runtime"`.
  - Unit, `root::tests::root_form_moves_the_call_one_place`: `{key: "add", verb: Some("--title"), args: ["T"]}` becomes `{key: "runtime", verb: "add", args: ["--title", "T"], root_form: true}`; `{key: "frictions", verb: "list"}` is unchanged; `{key: "new", …}` is unchanged.

- [ ] **Step 2: Run them and see them fail**
  Run: `scripts/with-slot.sh cargo test --test cli_box keyless` (and the other names), `scripts/with-slot.sh cargo test --lib root::tests`
  Expected: FAIL; the flag forms fail in clap with `unexpected argument`.

- [ ] **Step 3: Implement.** Give `BoxArgs.verb` `allow_hyphen_values = true` so a key-less verb's flags reach `root_form`, and keep `--json`, `--help` and `--project` before the key parsed by clap as today (the `old_forms_are_unchanged` test decides). Apply `root_form` once per call, after the project root is resolved and before `is_make`, `is_write`, `is_meaning` and `answer_of` read the call (the deferred-items memory asks for one parsed call; where exactly is the builder's choice). `usage_input` writes `key: null` when `root_form`. With no `runtime` ledger, a moved call refuses with `NOT DONE — this repository has no root ledger; make it with: codescout box new runtime --title Runtime`. `new` refuses `is_reserved_key` words.

- [ ] **Step 4: Run the tests and see them pass** (Step 2 commands), then `scripts/with-slot.sh cargo test --test cli_box` whole, expecting no other test to change.

- [ ] **Step 5: Commit** by pathspec: `feat(box): key-less box verbs act on the root ledger runtime; core verb names are reserved keys; the verb slot takes a hyphen word`.

### Task 3: Box candidates and the root `check`

**Files:**
- Modify: `src/cli/boxes/root.rs`, `src/cli/boxes/mod.rs` (`run_a_verb`: `check` with `root_form` calls `check_root`), `src/librarian/lifecycle/relations.rs` (`BACKWARD_LABELS`)
- Test: `src/cli/boxes/root.rs` tests, `src/librarian/lifecycle/relations.rs` tests, `tests/cli_box.rs`

**Interfaces:**
- Consumes: `ROOT_LEDGER`, `root_form` (Task 2); `CollectionSchema.candidate_min` (Task 1); `check::findings(root, key) -> Result<Findings>`.
- Produces:
  - `pub struct Candidate { pub topic: String, pub open: usize, pub entries: Vec<String> }` (entry keys, sorted).
  - `pub fn topics_of(meta: &EntryMeta) -> Option<Vec<String>>`: the `topics` field as a list of trimmed, lowercased, non-empty strings; `None` when absent, not a list, or empty.
  - `pub fn candidates(loaded: &LoadedCollection) -> Vec<Candidate>`: for each topic, the live `open`-class entries holding it; a topic is a candidate when that count is at least `candidate_min` (5 when absent). When live `decision` entries carry `not_a_box: <topic>`, only the entries created after the newest such decision's `created` date count. Sorted by `open` descending, then topic.
  - `pub fn check_root(exe: Result<&Path, &str>, root: &Path, json: bool, args: &[String], out: &mut dyn Write) -> Result<Outcome>`: the `findings` of `runtime`, then four root findings: open entries with no topic; a folder `.codescout/scripts/runtime/`; a root script whose stem is a live collection key (shadowed); a live collection whose key `is_reserved_key` (unreachable). Then the candidates. Exit 1 when any finding exists; candidates alone keep exit 0. `--json` gives `{"findings": …, "no_topic": [keys], "root_problems": [text], "candidates": [{topic, open, entries}]}`.
  - `BACKWARD_LABELS: [&str; 3] = ["Promoted from", "Supersedes", "Grown from"]`.

- [ ] **Step 1: Write the failing tests**
  - `root::tests::a_topic_with_five_open_entries_is_a_candidate`: 5 open entries with `topics: [gate]`, 4 with `[docs]` → one candidate `gate` with `open == 5`.
  - `root::tests::topics_are_trimmed_and_lowercased`: `["Gate "]`, `["gate"]` count as one topic; `topics: "gate"` (a string) and `topics: []` give `topics_of == None`.
  - `root::tests::a_not_a_box_decision_hides_its_topic_until_new_entries_come`: 6 open `gate` entries created 2026-11-01, a live `decision` with `not_a_box: gate` created 2026-11-10 → no candidate; 5 more created 2026-11-12 → candidate with `open == 5`.
  - `root::tests::terminal_and_archived_entries_do_not_count`: 5 entries, one `done` → no candidate.
  - `root::tests::candidate_min_from_the_readme_is_used`: `candidate_min: 2` and 2 open entries → candidate.
  - `cli_box::root_check_reports_findings_and_candidates`: a temporary repository with `runtime` (1 entry without topic, 5 with `gate`), `.codescout/scripts/runtime/x.py`, a root script `frictions.py` beside a live box `frictions`, and a live collection `list` → `codescout box check --json` exits 1 and names each of the four root findings and the candidate `gate`; `codescout box runtime check` exits per the ledger's own findings only.
  - `relations::tests::grown_from_is_backward`: `is_backward("Grown from")` and `is_backward("grown FROM")` are true.

- [ ] **Step 2: Run them and see them fail**
  Run: `scripts/with-slot.sh cargo test --lib -- root::tests relations::tests::grown_from_is_backward`, `scripts/with-slot.sh cargo test --test cli_box root_check_reports_findings_and_candidates`
  Expected: FAIL.

- [ ] **Step 3: Implement** the four functions and the label. `check_root` prints the text report as `check_box` does (scope line first), then runs a root `check.py` if one exists (`names::script(root, None, "check")`).

- [ ] **Step 4: Run the tests and see them pass**, then `scripts/with-slot.sh cargo test --lib lifecycle::relations` whole.

- [ ] **Step 5: Commit** by pathspec: `feat(box): the root check reports box candidates by topic, entries with no topic, and unreachable or shadowed names; Grown from is a backward relation`.

### Task 4: The short root view and cross-box `find`

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_root` and two helpers), `src/cli/boxes/read.rs` (`find_all`), `src/cli/boxes/mod.rs` (`find` with `root_form` calls `find_all`)
- Test: `src/cli/boxes/open.rs` tests, `src/cli/boxes/read.rs` tests, `tests/cli_box.rs`

**Interfaces:**
- Consumes: `candidates`, `ROOT_LEDGER` (Tasks 2, 3); `hot_view`.
- Produces:
  - `pub const ROOT_VIEW_CAP: usize = 4_000;` and `const ROOT_HOT_LINES: usize = 8;` in `open.rs`.
  - `fn first_paragraph(text: &str, max: usize) -> String` (the first non-heading paragraph, clipped at `max` bytes on a char boundary with `…`).
  - `fn first_sentence(readme: &str, max: usize) -> String` (after the frontmatter and the first heading; empty when none).
  - `pub fn find_all(root: &Path, args: &[String], json: bool) -> Result<Outcome>`: runs the per-box search over every live collection and prefixes each hit with its box key. `--meaning` with no key refuses: `NOT DONE — find --meaning searches one box; give its key: codescout box <key> find --meaning <text>`.

The text view, in this order (spec D3): the first paragraph of `harness.md` (at most 600 bytes) and `(the rest: .codescout/harness.md)`; `runtime (ledger): N of M open` and at most `ROOT_HOT_LINES` hot lines as `  - [<kind>] <title>`, or, with no ledger, `runtime: none; make it with: codescout box new runtime --title Runtime`; `boxes:` and one line per live box (key, lifecycle, hot count, first sentence at most 100 bytes), the warnings of today on their own lines; `candidates:` (at most three, then `and N more`); `verbs:` the core names and the root scripts; `templates:` the names; one `state:` line folding repository, branch, head, dirty paths, codescout version, Python environment, os and memory topics. When the text passes `ROOT_VIEW_CAP`, drop box lines from the end and say `… N more boxes (codescout box --json)`. `--json` keeps today's keys and adds `runtime_hot`, `boxes[].summary` and `candidates`.

- [ ] **Step 1: Write the failing tests**
  - `open::tests::the_root_view_fits_the_cap_on_a_heavy_tree`: a fixture with a 3,000-byte first paragraph in `harness.md`, 20 live boxes whose readmes have 200-character first sentences, one readme with no sentence, `runtime` with 30 open entries of 100-character titles, 5 candidates, 3 root scripts → the text `stdout.len() <= ROOT_VIEW_CAP`, it contains `(the rest: .codescout/harness.md)`, at most 8 lines start with `  - [`, and it contains `more boxes` when lines were dropped.
  - `open::tests::the_root_view_routes`: 3 boxes → each key appears once with its first sentence; the order is index, runtime, boxes, candidates, verbs, templates, state.
  - `open::tests::no_runtime_ledger_names_the_remedy`: the text contains `codescout box new runtime`.
  - `open::tests::json_view_keeps_its_keys`: `--json` has `index`, `collections`, `root_verbs`, `memory_topics`, and the new `runtime_hot`, `candidates`.
  - `read::tests::find_all_names_the_box_of_each_hit`: boxes `a` and `runtime` each with an entry titled `lock wait` → both hits, each prefixed with its key; `codescout box runtime find lock` (cli test `runtime_find_searches_only_runtime`) finds only the `runtime` hit.
  - `cli_box::keyless_find_meaning_refuses_with_the_remedy`.

- [ ] **Step 2: Run them and see them fail**
  Run: `scripts/with-slot.sh cargo test --lib -- open::tests read::tests::find_all_names_the_box_of_each_hit`, `scripts/with-slot.sh cargo test --test cli_box -- runtime_find_searches_only_runtime keyless_find_meaning_refuses_with_the_remedy`
  Expected: FAIL.

- [ ] **Step 3: Implement** the view and `find_all`. Update the existing `open_root` tests that assert the old line layout (`mod.rs` tests near `"root verbs:\n- top: Top verb.\n"`); keep each one's intent.

- [ ] **Step 4: Run the tests and see them pass**, then `scripts/with-slot.sh cargo test --lib cli::boxes` and `scripts/with-slot.sh cargo test --test cli_box`. In the main checkout: `codescout box | wc -c` and expect at most 4000.

- [ ] **Step 5: Commit** by pathspec: `feat(box): the root view is short and routes (index head, runtime hot view, one line per box, candidates, one state line; 4,000-byte cap); key-less find searches every box`.

### Task 5: The root verb `measure`

**Files:**
- Create: `.codescout/scripts/measure.py`, `tests/test_box_root_measure.py`

**Interfaces:**
- Consumes: key-less root scripts run with key `runtime` (Task 2), so the box commit step commits the new entry; the helper module `codescout` (`codescout.doc.create`, or part 2's `codescout.box.add`).
- Produces: `measure.run(argv: list[str], now: datetime | None = None) -> int`, CLI `codescout box measure [--days N] [--dry-run] [--db PATH]`.

The entry (kind `measurement`, `topics: ["runtime-experiment"]`) holds three sections with method, window and blind spot, as spec D7:

- **Emergence:** readmes under `docs/trackers/` with a line `**Grown from:** [[runtime]]`; `runtime` entries with status `promoted` in the window; live `decision` entries with `not_a_box`.
- **Closure:** per ISO week of the window, entries opened and closed (from each entry's `log:` items), the net open count at each week's end, the age in days of the oldest open entry.
- **Navigation:** from `usage.db`, the share of sessions (distinct `cc_session_id`, root sessions only, as `residuals/measure-usage.py` excludes subagents) whose first `call:box` row has `input.key == null` and verb `open`; the count of `call:box` rows whose result names `no collection`; the count of `memory` rows whose input has `box == "runtime"`.

- [ ] **Step 1: Write the failing tests** (load the verb by path with a fake `codescout` module, as `tests/test_box_residuals_measure_usage.py` does; build the tree and a small SQLite file in `tmp_path`)
  - `test_emergence_counts_grown_boxes_and_rejections`: one readme with `**Grown from:** [[runtime]]`, one `not_a_box` decision → the entry body says `grown boxes: 1` and `rejected candidates: 1`.
  - `test_closure_counts_per_week`: entries opened 2026-11-02, 2026-11-03 and closed 2026-11-10 → week 2026-W45 opened 2, week 2026-W46 closed 1, net open 1 at the end of W46.
  - `test_navigation_share_of_root_first_sessions`: two sessions, one whose first `call:box` row is `{"key": null, "verb": "open"}` → `root-first sessions: 1 of 2`.
  - `test_dry_run_files_nothing`: `--dry-run` prints the body and calls no create.
  - `test_the_entry_is_a_measurement_with_its_topic`: the create call has kind `measurement` and `fields.topics == ["runtime-experiment"]`.

- [ ] **Step 2: Run them and see them fail**
  Run: `python3 -m pytest tests/test_box_root_measure.py -q`
  Expected: FAIL (no verb file).

- [ ] **Step 3: Implement** the verb. First docstring line: `File the numbers of the runtime experiment: grown boxes, closure per week, root-first sessions.` It writes only through the door (`tests/test_box_verbs_write_only_through_the_door.py` must still pass).

- [ ] **Step 4: Run the tests and see them pass:** `python3 -m pytest tests/test_box_root_measure.py tests/test_box_verbs_write_only_through_the_door.py -q`.

- [ ] **Step 5: Commit** by pathspec: `feat(box): the root verb measure files the numbers of the runtime experiment`.

### Task 6: Teaching, the experiment entry, and integration

**Files:**
- Modify: `.codescout/harness.md` (first paragraph; "Add a verb" says a root script runs as `codescout box <verb>`), the file that holds `ROOT_HELP` after the merge, `.codescout/system-prompt.md`
- Create (by the command): one `decision` entry in `runtime`
- Test: `src/cli/boxes/core.rs` tests (card budget), `src/prompts/` surface tests

**Interfaces:**
- Consumes: everything above.

- [ ] **Step 1: Write the failing test** `core::tests::root_help_teaches_the_keyless_form`: `ROOT_HELP` contains `codescout box add` and `codescout box runtime`; the existing card-budget test (800 bytes) still passes.

- [ ] **Step 2: Run it and see it fail.** Run: `scripts/with-slot.sh cargo test --lib core::tests`. Expected: FAIL on the new test only.

- [ ] **Step 3: Write the text.**
  - `harness.md` first paragraph (at most 600 bytes, it is what the root view prints): what the harness is, that `codescout box` is the entry point, that `codescout box add` files anything with no other box in `runtime`, and that each listed box says what it takes.
  - `ROOT_HELP`: one line each for `codescout box add|list|show|now|close` (the root ledger), `codescout box runtime …` (the same ledger, box view), and `codescout box check` (findings and box candidates).
  - `.codescout/system-prompt.md`: one line that the open items at the end of a session which no box takes go to `codescout box add` (spec D6), and one line on box candidates (spec D5: a candidate is a report; growing a box is `box new` then `promote`). Follow `src/prompts/README.md` for this surface; bump nothing unless that file says to.

- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib core::tests` and the prompt-surface tests named in `src/prompts/README.md`. Expected: PASS.

- [ ] **Step 5: Integration.** In the main checkout after the branch lands: run `./scripts/gate.sh` once; `codescout box | wc -c` (at most 4000); `codescout box check` (expect exit 0 or only real findings).

- [ ] **Step 6: File the experiment entry.** `codescout box add` with kind `decision`, `topics: ["runtime-experiment"]`, title `Runtime experiment: review on <ship date + 30 days>`, and the body of spec D7's rule (worked, failed, extend once).

- [ ] **Step 7: Commit** the text by pathspec (the decision entry is committed by the box): `docs(box): teach the key-less root verbs and the runtime ledger in the root help, the harness index and the system prompt`.

## Outcome

(Filled at the end: what ran, what differed from this plan, what stays open.)
