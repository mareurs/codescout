# Box core, part 1: reads, the open view, the core card and help — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every box answers `list`, `show`, `find` and `help` from the binary, opens with what the box adds first, and teaches the core once per session.

**Architecture:** `run_a_verb` (`src/cli/boxes/mod.rs`) asks a new module `core` before it looks for a script, as it asks `check` today. The read verbs live in a new module `read` and work on `LoadedCollection` from `load_collection`, so they need no catalog, no server and no Python. The card is one text in `core`; "first call of the session" is a `GuideLedger` file of its own, as the door keeps one (`attach_door_guide`, `src/cli/call.rs`).

**Tech Stack:** Rust (clap, serde_json, chrono), the lifecycle loader in `src/librarian/lifecycle/`.

**Spec:** `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md` (approved 2026-11-21). Read it before any task. This plan covers its sections 1 (read verbs only), 2, 4 (reads), 6, 7 (the open view) and 9, and steps 2 and part of 5 of its order. Part 2 waits for `feat/door-text-20261121` to land and holds: the write verbs (`add`, `now`, `edit`, `close`), `find --meaning`, the removal of the two `add.py` files, the `codescout.box.*` helpers, the readme budget finding of `check` and the readme diet.

## Global Constraints

- The core of this part is exactly `check`, `find`, `help`, `list`, `show`. These names are reserved in every box: a script `.codescout/scripts/<key>/<name>.py` with one of them is never run. `add.py` in `horizon` and `residuals` keeps running: `add` is not a core name until part 2.
- A read verb reads the folder through `load_collection(root, key)` and the entry files. It makes no `doc` call, opens no catalog and starts no Python.
- Refusals keep the forms of `src/cli/boxes/mod.rs`: `NOT DONE — <reason>` (the verb refused) and `NOT SHOWN — <reason>` (the box cannot be shown), exit 2, one line. With `--json`: `{"done":false,"not_done":…}` and the `not_shown` shape of `cli::hot_view`. Exit 0 means shown.
- Every verb takes `--json` and then prints one JSON object and a newline.
- A negative result names its scope (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`): what was searched, how many entries, what was left out and the flag that adds it.
- The core card is at most 800 bytes. A test holds the number. The card of this part teaches no input form, because no core verb of this part takes a body; part 2 adds its lines inside the same 800 bytes.
- Agent-facing text states the current situation only: no "no longer", "formerly", "was" (`src/prompts/README.md` rule 9).
- `codescout hot-view` and its output do not change. The companion hook reads it.
- Shared checkout: work in a worktree under `.worktrees/`, commit by pathspec, never `git add -A` (`docs/conventions/shared-checkout-commit-sequence.md`). Before completing: `./scripts/gate.sh`.
- Read `docs/PROGRESSIVE_DISCOVERABILITY.md` before Task 2: the read verbs return lists.

## Review Focus

1. **A subagent shares its parent's `CLAUDE_CODE_SESSION_ID`**, so it never gets the card when the parent already had it. The one-line core that replaces the card must name `codescout box help`. Pinned in Task 5.
2. **An entry file that does not parse** (`CollectionNode::unparsed`): `list` must count it in its footer and name `check`; it must not vanish. Pinned in Task 2.
3. **A fragment that fits a live entry and an archived one**: the live one is taken. Two live entries: a refusal that lists both. Pinned in Task 2.
4. **A title with a newline, a pipe or 300 characters**: a `list` line stays one line and is clipped; `--json` carries the title whole. Pinned in Task 2.
5. **`find` with regex metacharacters** (`a.b(`): a literal, case-insensitive substring; no regex is built. Zero hits is exit 0 with the scope line. Pinned in Task 4.

---

### Task 1: The core table, the dispatch, `help` and `--help`

**Files:**
- Create: `src/cli/boxes/core.rs`
- Modify: `src/cli/boxes/mod.rs` (`BoxArgs`, `show`, `run_a_verb`), `src/cli/boxes/names.rs` (add `docstring`), `src/main.rs:229` only if the help attribute must sit on the `Box` variant
- Test: in-module tests of `core.rs` and `mod.rs`; `tests/cli_box.rs` for the flag

**Interfaces:**
- Produces:
  - `pub struct CoreVerb { pub name: &'static str, pub usage: &'static str, pub summary: &'static str }`
  - `pub const CORE: &[CoreVerb]` — the five verbs, sorted by name.
  - `pub fn is_core(name: &str) -> bool`
  - `pub const CARD: &str` — the text below, exactly.
  - `pub fn core_line() -> String` — `core: check find help list show (codescout box help)\n`, built from `CORE`.
  - `pub fn help_text(root: &Path, key: Option<&str>, verb: Option<&str>) -> Result<String>` — no verb: `CARD`; a core verb: its usage and summary; a script verb of `key`: the module docstring; anything else: an error naming the verbs of the box.
  - `pub fn docstring(text: &str) -> String` in `names.rs` — the whole first docstring of a Python file, dedented; empty when there is none.
  - `BoxArgs` gets `pub help: bool`.

The card, exact copy:

```
box core: the verbs every box has (shown once per session; `codescout box help` shows it again)
  codescout box <key>                open: what the box adds, its verbs, the hot view, its rules
  codescout box <key> list           live entries: key, status, title   [--status S] [--all]
  codescout box <key> show <entry>   status and the Now section         [--full] [--section H]
  codescout box <key> find <text>    entries whose title or body holds the text   [--all]
  codescout box <key> check          the findings of the box
  codescout box <key> help [verb]    this card, or one verb
<entry>: a key, or a fragment of a key or a title that fits one entry.
Exit 2 with `NOT DONE — <reason>` or `NOT SHOWN — <reason>` is a refusal. --json gives one JSON object.
```

- [ ] **Step 1: Write the failing tests** in `core.rs`:
  - `the_card_is_at_most_800_bytes_and_names_every_core_verb` — `CARD.len() <= 800`; for each `v` in `CORE`, `CARD.contains(v.name)`.
  - `the_core_is_exactly_five_verbs_sorted` — names `["check","find","help","list","show"]`.
  - `help_of_a_script_verb_is_its_module_docstring` — a temp repo with `.codescout/scripts/k/note.py` whose docstring has three lines; `help_text(root, Some("k"), Some("note"))` holds all three.
  - `help_of_an_unknown_verb_names_the_verbs_of_the_box` — the error text holds `list` and `note`.
  and in `mod.rs` tests:
  - `a_script_with_a_core_name_is_not_run` — `.codescout/scripts/k/list.py` exists; `codescout box k list` returns the core's outcome (Task 2 fills it; here assert only that `run_verb` is not reached: pass `exe = Err("no binary")` and assert the outcome is not the `no codescout binary` refusal).
  - `box_help_prints_the_card` and `box_key_help_prints_the_card` — `key = Some("help")`, and `key = Some("k"), verb = Some("help")`.
  and in `tests/cli_box.rs` (real binary):
  - `verb_help_flag_prints_the_verbs_help_not_the_help_of_box` — `codescout box <key> list --help` holds `list` usage text and does not hold `Project root override`; `codescout box --help` still holds `Project root override`.

- [ ] **Step 2: Run them to see them fail**
  Run: `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(core::) | test(boxes::tests) | binary(cli_box)'`
  Expected: FAIL (`core` does not exist).

- [ ] **Step 3: Implement.**
  - `BoxArgs`: `#[command(disable_help_flag = true)]` on the struct (on the `Box` variant in `src/main.rs` if clap does not take it from the `Args` struct; the `tests/cli_box.rs` test decides) and a field `#[arg(long, short = 'h', action = clap::ArgAction::SetTrue)] pub help: bool`. In `show`, `help` with no key prints clap's own long help of `box` (`<BoxArgs as clap::Args>` through a `clap::Command`), so `codescout box --help` reads as today. With a key and a verb, `help` or a `--help`/`-h` among `args` of a core verb prints `help_text`. A script verb gets `--help` only from `BoxArgs.help` (before its arguments start); `--help` after its first argument stays the script's.
  - `show`: `(Some("help"), verb)` → `help_text(root, None, verb)`. `help` is a reserved key.
  - `run_a_verb`: `"help"` and the other core names are matched before the script path. Until Tasks 2 to 4 land, `list`, `show` and `find` return `not_done(json, "not built")`; replace each in its task.
- [ ] **Step 4: Run the tests to see them pass** — the Step 2 command. Expected: PASS.
- [ ] **Step 5: Commit** `core.rs`, `mod.rs`, `names.rs`, `tests/cli_box.rs`: `feat(box): a core of built-in verbs is asked before a script; help and --help answer for the box, a core verb and a script verb`.

### Task 2: Entry resolution and `list`

**Files:**
- Create: `src/cli/boxes/read.rs`
- Modify: `src/cli/boxes/mod.rs` (dispatch `list`)
- Test: in-module tests of `read.rs`

**Interfaces:**
- Consumes: `load_collection`, `LoadedCollection`, `CollectionNode { schema, entries, unparsed }`, `EntryNode { rel_path, key, archived, meta }`, `EntryMeta { title, status, status_since, created, entry_kind }`, `StatusClass`.
- Produces:
  - `pub struct Row<'a> { pub node: &'a EntryNode, pub live: bool }` — `live` is "not archived and its status class is not `Terminal`".
  - `pub fn rows(loaded: &LoadedCollection) -> Vec<Row<'_>>` — the entries of this collection folder, newest `created` first, key as the tie-break.
  - `pub fn resolve<'a>(rows: &'a [Row<'a>], wanted: &str) -> Result<&'a Row<'a>, String>` — in this order, the first rule with at least one match decides: the key equal; the key holding the fragment; the normalised title equal; the normalised title holding the normalised fragment. Within the deciding rule, one live match wins over archived ones; two or more matches of the same liveness are an `Err` that lists up to 8 as `<key>  <title>`; no match is an `Err` that says how many entries were searched and names `codescout box <key> list`. Normalise as `normalise` in `src/memory/intent/boxes.rs` (lowercase, punctuation removed, whitespace collapsed).
  - `pub fn list(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome>`

`list` text, one line per row: `<key>  <status>  <title>`, the title on one line (newlines and tabs become spaces) and clipped to 100 characters with `…`. Then one footer line: `<n> live of <total> entries; <t> terminal and <a> archived are not shown (--all)`, and, when `unparsed` is not empty, `<u> files do not parse: codescout box <key> check`. `--status <s>` keeps the rows of that status; a status the schema does not declare is a `NOT DONE` that lists the declared ones. `--all` shows every row. JSON: `{"shown":true,"key":…,"entries":[{"key","status","title","kind","path","archived"}],"hidden":{"terminal":t,"archived":a},"unparsed":[…]}` with titles whole.

- [ ] **Step 1: Write the failing tests** (fixture: a temp repo as `Repo` in `mod.rs` tests, with a ledger readme `statuses: {open: open, fixed: terminal}` and entries written by hand):
  - `list_shows_live_entries_newest_first_and_counts_the_rest`
  - `list_all_shows_terminal_and_archived`
  - `list_status_filters_and_an_undeclared_status_lists_the_declared_ones`
  - `an_unparsed_file_is_counted_in_the_footer_and_names_check` (Review Focus 2)
  - `a_title_with_a_newline_a_pipe_and_300_characters_is_one_clipped_line_and_whole_in_json` (Review Focus 4)
  - `resolve_takes_the_live_entry_over_an_archived_one` and `resolve_refuses_two_live_matches_and_lists_both` (Review Focus 3)
  - `resolve_tries_the_key_before_the_title`
  - `resolve_with_no_match_says_how_many_entries_were_searched`
  - `an_empty_box_lists_nothing_and_says_so` — `0 live of 0 entries`, exit 0.
- [ ] **Step 2: Run them to see them fail** — `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(boxes::read::)'`. Expected: FAIL.
- [ ] **Step 3: Implement** `rows`, `resolve`, `list` and the dispatch arm.
- [ ] **Step 4: Run them to see them pass.** Expected: PASS.
- [ ] **Step 5: Commit** `read.rs`, `mod.rs`: `feat(box): list shows the live entries of a box from its folder, and an entry is named by a key or a fragment that fits one`.

### Task 3: `show`

**Files:**
- Modify: `src/cli/boxes/read.rs`, `src/cli/boxes/mod.rs` (dispatch), `src/memory/intent/boxes.rs` (`entry_section` becomes `pub(crate)`)
- Test: in-module tests of `read.rs`

**Interfaces:**
- Consumes: `resolve` (Task 2); `entry_section(body, "Now") -> String` (`src/memory/intent/boxes.rs`), which spells the heading of the entry's `Now` section; the section reader that `read_file(heading=…)` uses for markdown (find it under `src/tools/markdown/`; it must be the one that produces the `available headings:` text) — do not write a second heading parser.
- Produces: `pub fn show(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome>`

Text: line 1 `<key>  [<status> since <status_since>]  <kind>`, line 2 the title, line 3 `path: <rel_path>`, a blank line, then the body of the `Now` section. With no `Now` section: `no Now section; sections: <h1>, <h2>, …  (--section <heading> or --full)`. `--full` prints the whole body. `--section <heading>` prints that section; a heading the entry does not have is a `NOT DONE` that lists the entry's headings. `--full` with `--section` is a `NOT DONE`. No `<entry>` argument is a `NOT DONE` that shows the usage line. JSON: `{"shown":true,"key":…,"status":…,"status_since":…,"kind":…,"title":…,"path":…,"section":"Now"|null|<heading>,"text":…,"sections":[…]}`.

- [ ] **Step 1: Write the failing tests:** `show_prints_the_status_line_and_the_now_section`; `show_without_a_now_section_lists_the_sections`; `show_full_prints_the_whole_body`; `show_section_prints_one_section_and_a_miss_lists_the_headings`; `show_finds_a_now_section_at_level_three` (the body `## Goal … ### Now …`); `show_of_an_archived_entry_works_and_says_archived` (line 1 ends with `archived`); `show_without_an_entry_is_not_done_with_the_usage`.
- [ ] **Step 2: Run them to see them fail** — `-E 'test(boxes::read::show)'`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them to see them pass.**
- [ ] **Step 5: Commit**: `feat(box): show prints an entry's status and its Now section, or one section, or the whole entry`.

### Task 4: `find`

**Files:**
- Modify: `src/cli/boxes/read.rs`, `src/cli/boxes/mod.rs` (dispatch)
- Test: in-module tests of `read.rs`

**Interfaces:**
- Produces: `pub fn find(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome>`

`find <text>` takes the text as one argument (several arguments are joined with one space). It is a literal, case-insensitive substring over the title and the body of each live row; `--all` adds the terminal and archived rows. One line per entry that matches: `<key>  <status>  <title, clipped as in list>`, then `  L<n>: <the first matching line, clipped to 120>` when the match is in the body. The last line is always the scope: `<h> of <n> live entries of <key> hold "<text>" (title and body; <t> terminal and <a> archived not searched: --all)`. Zero hits is exit 0. An empty text is a `NOT DONE`. JSON: `{"shown":true,"key":…,"text":…,"hits":[{"key","status","title","path","line":n|null,"match":…}],"searched":n,"not_searched":{"terminal":t,"archived":a}}`.

- [ ] **Step 1: Write the failing tests:** `find_matches_title_and_body_without_case`; `find_takes_regex_characters_literally` — the text `a.b(` matches only an entry that holds `a.b(` (Review Focus 5); `find_with_no_hit_is_exit_0_and_names_what_it_searched` — the scope line holds `0 of 2 live entries` and `--all`; `find_all_reaches_an_archived_entry`; `find_with_an_empty_text_is_not_done`; `find_reads_an_entry_whose_body_is_not_utf8_as_no_match_and_counts_it` — the scope line adds `1 file not read`.
- [ ] **Step 2: Run them to see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them to see them pass.**
- [ ] **Step 5: Commit**: `feat(box): find searches the title and body of a box's entries as literal text and always names what it searched`.

### Task 5: The open view and the card, once per session

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_box`), `src/cli/boxes/mod.rs` (`evaluate`, `run`, `show`), `src/cli/boxes/names.rs` (`verbs` leaves out core names; add `shadowed`), `src/cli/boxes/check.rs` (`Findings`), `src/cli/call.rs` (`guide_hints_dir` becomes `pub(crate)`)
- Test: in-module tests of `open.rs`, `mod.rs`, `check.rs`; `tests/cli_box.rs`

**Interfaces:**
- Produces:
  - `pub struct Session { pub id: Option<String>, pub hints_dir: Option<PathBuf> }`, `Session::none()`, `Session::from_env()` (`CLAUDE_CODE_SESSION_ID`, empty is `None`; `crate::cli::call::guide_hints_dir()`).
  - `pub fn first_box_call(session: &Session) -> bool` in `core.rs` — `false` with no id; else `GuideLedger::load(&format!("box-{id}"), dir).insert("box-core".into())`.
  - `pub fn evaluate_in(args: &BoxArgs, cwd: &Path, today: NaiveDate, exe: Result<&Path, &str>, session: &Session) -> Outcome`; `evaluate` keeps its signature and calls it with `Session::none()`; `run` uses `Session::from_env()`.
  - `pub fn shadowed(root: &Path, key: &str) -> Vec<String>` in `names.rs` — the script files of the box whose stem is a core name.
  - `Findings` gets `pub shadowed: Vec<String>`; `is_empty` and `render_text` include it: `<file>: a script with the name of a core verb is never run; give it another name`.

The text of `codescout box <key>`, in this order:

1. `CARD` and a blank line when `first_box_call` is true; else `core_line()`.
2. `<key> (<ledger|stream|temp>): <schema.title>`
3. `kinds: <a>, <b>` and `fields: <x>, <y>` on one line each, only when not empty.
4. `statuses: <name> (<class>), …; a new entry starts as <initial_status>`
5. `own verbs:` and one `- <name>: <first docstring line>` per script that is not shadowed, or `own verbs: none`.
6. `shadowed scripts, never run: <files>` only when there are any.
7. A blank line, the hot view as today, a blank line.
8. The readme body.

For the root (`codescout box`): item 1, then the output of today unchanged. For a verb run (`codescout box <key> <verb>`), core or script: when `first_box_call` is true, `CARD` and a blank line go first on stdout, except under `--json`, where a key `"core_card": "<CARD>"` is added to an object answer of a core verb and nothing is added to a script's output. JSON of the open view adds `"core": [names]`, `"core_card": CARD|null`, `"schema": {"title","kinds","fields","statuses":{name: class},"initial_status"}`, `"shadowed": […]`, and keeps `"readme"`, `"hot_view"`, `"verbs"`.

- [ ] **Step 1: Write the failing tests:**
  - `the_first_box_call_of_a_session_prints_the_card_and_the_second_prints_the_core_line` — a `Session` with an id and a temp `hints_dir`; the second outcome holds `core: check find help list show (codescout box help)` and not the card's first line (Review Focus 1).
  - `another_session_gets_the_card_again`; `no_session_id_never_prints_the_card_and_always_prints_the_core_line`.
  - `the_card_of_a_session_is_spent_by_a_verb_run_as_well_as_by_an_open` — first call is `list`, second is the open view with the core line.
  - `the_open_view_puts_the_schema_and_the_verbs_before_the_hot_view_and_the_readme_last` — assert the byte positions are ascending for: the title line, `statuses:`, `own verbs`, the `hot view:` line, `The readme body.`
  - `a_script_with_a_core_name_is_listed_as_shadowed_and_check_reports_it`.
  - `the_root_view_keeps_its_text_after_the_core_line` — the output with `Session::none()` is the core line followed by exactly today's text (compare against `open_root` called directly).
  - `json_of_the_open_view_carries_core_schema_and_shadowed`.
  - Update `opening_a_box_lists_a_verb_and_forgets_it_when_deleted`, `json_shapes` and the tests of `tests/cli_box.rs` that compare the open text: `verbs:` is `own verbs:` now.
- [ ] **Step 2: Run them to see them fail** — `-E 'test(boxes::) | binary(cli_box)'`.
- [ ] **Step 3: Implement.** Grep the repository for readers of the old text before changing it: `rg -n "codescout box" tests .codescout/scripts ../claude-plugins/codescout-companion/hooks` and fix each reader that parses `verbs:`.
- [ ] **Step 4: Run them to see them pass.**
- [ ] **Step 5: Commit**: `feat(box): a box opens with the core line, what the box declares and its own verbs first, and the readme last; the core card is printed at the first box call of a session`.

### Task 6: A usage row for each core verb run

**Files:**
- Modify: `src/cli/boxes/mod.rs` (`run`)
- Test: `tests/cli_box.rs` (real binary, a temp project, `usage.db` read back with `rusqlite` as `tests/cli_call.rs` does for the door)

**Interfaces:**
- Consumes: `crate::usage::door::record_call(project, tool, &input, &started_at, latency_ms, cc_session_id, &result)` (`src/usage/door.rs`). Read it and `call_tool` (`src/cli/call.rs`) first: the row is written after the verb returned and before stdout is written, and a failure of the record goes to `tracing::warn!`, never to stdout.
- Produces: one row per run of `list`, `show`, `find`, `help`, `check` and of the open view, with `tool = "box"` (the door stores it as `call:box`) and `input = {"key": <key or null>, "verb": <verb or "open">, "args": […]}`. The result passed is `Ok(json!({"code": 0}))` for exit 0 and `Err(<the one-line reason>)` for a `NOT DONE` or `NOT SHOWN`. A script verb gets no row here: it records its own door calls.

- [ ] **Step 1: Write the failing tests:** `a_core_verb_run_leaves_one_call_box_row_with_its_key_and_verb`; `a_refused_core_verb_leaves_a_row_with_the_reason` (`show` with no entry); `a_script_verb_run_leaves_no_call_box_row`.
- [ ] **Step 2: Run them to see them fail** — `-E 'binary(cli_box)'`.
- [ ] **Step 3: Implement.** If `record_call` needs a `CurrentProject` that `run` cannot build without the catalog, stop and report: do not open the catalog for a read verb.
- [ ] **Step 4: Run them to see them pass.**
- [ ] **Step 5: Commit**: `feat(box): each core verb run and each open writes one call:box usage row, refusals included`.

### Task 7: Teach, and run it on the six boxes of this repository

**Files:**
- Modify: `.codescout/harness.md` (a section `## The core verbs` before `## Add a verb`: the five names, that they are reserved, that `codescout box help` prints the card; in `## Add a verb`, step 1 says a verb's name must not be a core name), `.codescout/system-prompt.md` (the Project Rules line that names `codescout box frictions note` gains: `codescout box <key> list|show|find` read a box, `codescout box help` shows the core), the doc comment at the top of `src/cli/boxes/mod.rs`
- Test: the prompt gates

- [ ] **Step 1: Edit the three texts.** Current situation only.
- [ ] **Step 2: Run the prompt gates** — `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(prompt_surfaces_reference_only_real_tools) | test(reader_docs_contain_no_retired_call_forms) | test(claude_md_stays_within_its_byte_budget)'`. Expected: PASS. `ONBOARDING_VERSION` is not bumped (`src/prompts/README.md` § Versioning: `.codescout/system-prompt.md` is not the `onboarding_prompt` slice).
- [ ] **Step 3: Live run with the built binary** (`cargo build --no-default-features` through `scripts/with-slot.sh`; run the binary from the slot's `target/`, not the installed one) in the main checkout, for each of `albert-feedback`, `context-migration`, `frictions`, `horizon`, `residuals`, `work-streams`: `box <key>`, `box <key> list`, `box <key> list --all`, `box <key> find the`, and `box <key> show <the first key that list printed>`. Record for each box: exit codes, the byte size of the open view, and whether `list --all` prints as many rows as `ls <dir> | grep -v readme.md | wc -l` minus the unparsed count. A difference is a finding: stop and report it.
- [ ] **Step 4: Record the run** in the plan's `## Outcome` section (add it): the table of Step 3, and the size of `box frictions` against the 12,922 bytes measured on 2026-11-21 (frictions entry `2026-11-21-codescout-box-frictions-is-12-9-kb-over-the-inline-budget-so`). The readme is not shortened in this part, so the size stays above the inline budget; what must hold is that the first 1,900 bytes hold the core line, the schema lines and the own verbs.
- [ ] **Step 5: Commit** the three texts and the plan: `docs(box): the harness index and the system prompt name the core verbs; part 1 outcome recorded`.

### Finish

- [ ] `./scripts/gate.sh` on the branch tip. All lanes 0.
- [ ] Whole-branch review by a fresh Opus reviewer. Its brief tells it to load `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion` with the Skill tool, and names the spec, this plan and the five Review Focus lines.
- [ ] Integrate into `experiments` by `docs/RELEASE.md` (read the tip, read the delta, re-gate when code moved, `--ff-only`). No push.
- [ ] `./scripts/rb.sh`, so the installed binary has the core; the operator tests it live. Post a notice: the core read verbs exist, `verbs:` is `own verbs:` in the open view, `help` is a reserved key and the five names are reserved verb names.
- [ ] Remove the worktree with `scripts/worktree-remove.sh`. Close frictions entry `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a` only after a live `codescout box frictions note --help` prints the docstring of `note.py`; cite the commit by SHA and `git patch-id --stable`.


## Outcome

Live run of Task 7, 2026-11-21: the binary built from the worktree (`cargo build --no-default-features`, leased slot, build and runs in one `with-slot.sh` command), run with `--project` on the main checkout. Each box ran under its own `CLAUDE_CODE_SESSION_ID`, so the open view is the first call of a session and carries the core card.

| Box | open: exit, bytes | list | list --all: exit, rows | folder entries | find the | show first key | show bytes |
|---|---|---|---|---|---|---|---|
| albert-feedback | 0, 4564 | 0, 3 rows | 0, 25 | 25 | 0 | 0 | 388 |
| context-migration | 0, 3079 | 0, 4 rows | 0, 4 | 4 | 0 | 0 | 368 |
| frictions | 0, 14413 | 0, 43 rows | 0, 43 | 43 | 0 | 0 | 387 |
| horizon | 0, 7063 | 0, 15 rows | 0, 16 | 16 (see below) | 0 | 0 | 382 |
| residuals | 0, 4610 | 0, 5 rows | 0, 39 | 39 | 0 | 0 | 1004 |
| work-streams | 0, 3288 | 0, 4 rows | 0, 4 | 4 | 0 | 0 | 690 |

Rows are the lines of the output without the footer line. No footer named an unparsed entry. The folder count is `ls docs/trackers/<lifecycle>/<key>/` without `readme.md`, taken as the exact name `readme.md`.

Finding, `horizon`: `ls <dir> | grep -v readme.md | wc -l` prints 15 while `list --all` prints 16 rows and its footer says `15 live of 16 entries`. The folder holds 17 files: `readme.md` and 16 entries. The substring filter `grep -v readme.md` also drops two entry files whose names contain `readme.md` (`2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names.md`, `2026-11-18-box-to-box-edges-are-relation-lines-in-the-readme.md`); both are in the `list --all` output. With the exact exclusion the counts agree (16 and 16). The other five boxes agree under both filters.

`frictions` size: 12,922 bytes measured on 2026-11-21 before this part; now 14,413 bytes on a first call (card, 719 bytes more than the one-line core) and 13,694 bytes without a session id (the one `core:` line). In both, `own verbs:` starts at byte 1045 (card) or 326 (core line) and `hot view:` at byte 1547 or 828, so the first 1,900 bytes hold the core (card or line), the schema lines and the four own verbs. The total stays above the inline budget; the readme is not shortened in this part.

Latency of `box frictions` (milliseconds, debug build, three runs each): no session id 89, 88, 87; a fresh session id (card printed, ledger file written) 151, 174, 166; a session id already seen 156, 153, 155. `~/.local/state/codescout/guide_hints/` held 2,471 files before the run (2,481 after nine fake sessions, removed afterwards). Nothing was changed for this.

Prompt gates run and passed: `prompt_surfaces_reference_only_real_tools`, `reader_docs_contain_no_retired_call_forms`, `claude_md_stays_within_its_byte_budget` (3 of 3). `ONBOARDING_VERSION` is not bumped: `src/prompts/README.md` § Versioning bumps it for the `onboarding_prompt` slice and `build_system_prompt_draft()` only, and `.codescout/system-prompt.md` is neither.
