# Box Core Part 2: the Write Verbs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box <key> add|now|edit|close` run in the binary for every box, with no script and no Python; `find --meaning`, the `codescout.box.*` Python helpers, the readme budget and the teaching pass follow, and the two `add.py` copies are removed.

**Architecture:** the four write verbs join the `CORE` table of `src/cli/boxes/core.rs`, so the dispatcher, the card, the help, the reserved names and the usage rows (`usage_input` asks `core::is_core`) already treat them as core. The pure logic of `src/memory/intent/boxes.rs` (`normalise`, `edit_in_entry`, `entry_section`, the close rule) and its door calls run from both doors through one small trait, `DocDoor`, which replaces the `(&dyn Tool, &ToolContext)` pair those functions take today. Reads and the duplicate check come from the folder (`load_collection`, `read::rows`, `read::resolve`); only the write goes through `doc`.

**Tech Stack:** Rust (`clap`, `serde_json`, `tokio`), `src/cli/boxes/`, `src/cli/text_fields.rs`, `src/cli/py/codescout.py`, pytest for the Python helper, `tests/cli_box.rs` for the real binary.

**Spec:** `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md` (approved 2026-11-21). Part 1 is `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`; this plan is its sections 1 (write verbs, `find --meaning`), 3, 4 (writes), 5, 7 (helpers), 8 and 9 (write rows), and steps 3, 4 and 5 of its order. Door-text (`72b0156ab`) is on `experiments`, so `src/cli/text_fields.rs` is final enough to use.

**Out of scope:** `promote`, `end` and the terminal statuses (build step 1 of the lifetimes spec); the scratch box; moving `frictions`, `residuals/measure-usage` or `albert-feedback` verbs to Rust; removing `memory(box=…)` from MCP (see Decisions for the operator).

## Recon (read 2026-11-21 at `experiments` `3bfe02cf3`)

Two places where the spec and the code disagree. The code wins.

1. **Spec § 4 does not typecheck.** It says the write verbs call the functions of `src/memory/intent/boxes.rs` "on a context from `cli::open_ctx`". Those functions take `crate::tools::{Tool, ToolContext}` (the server's pair, with an `Agent`). `cli::open_ctx` returns `crate::librarian::tools::ToolContext`, and the door's tool is `crate::librarian::tools::Tool`. They use `ctx` only to pass it on to `doc.call(input, ctx)` (lines 77, 145, 261). So the seam is one trait, Task 1.
2. **`open_box` and `live_entries` go through the catalog** (`doc get`, `doc find`). The 2026-11-21 refusal of `memory(box="frictions")` came from that. Reads of the CLI already use the folder. Whether `doc create` with `collection: <key>` also resolves the key through the catalog is **not verified**; Task 1 Step 1 checks it first, because if it does, a file-based `open_box` only moves the failure.

Already done by part 1, so not in this plan: the shadowed-verb finding of `check` (`Findings.shadowed`), the reserved core names, `--help` of a script verb, the core card and the `call:box` rows of the read verbs.

## Global Constraints

- The core card is at most 800 bytes (`the_card_is_at_most_800_bytes_and_names_every_core_verb`); part 2 adds its lines inside that number.
- A `check` finding for a readme body above 2,000 bytes.
- A refusal prints `NOT DONE — <reason>` and exits 2.
- Core names are reserved: a script with a core name is never run.
- `add` commits the entry it created when the readme says `commit: new-entries`, through `commit::commit_new_entries`. `now`, `edit` and `close` do not commit: each prints the one line `git add -- <path> && git commit -m <msg> -- <path>` to run (the plain form, because the repository's own commit guards read the command as typed: a `:(literal)` prefix leaves the staged path with no owner in `post-index-change-stage-log.sh`, and `GIT_LITERAL_PATHSPECS=1` reaches the hooks and disarms the `-- '*.md'` listings of two pre-commit guards; the message and the path go through `util::text::shell_quote`; an entry key is a slug, so a file name made by a verb has no glob character, and a hand-written one is committed by hand; the entry may be untracked, and `git commit -- <untracked>` fails).
- Each core verb run writes one `call:box` row (`usage_input` in `src/cli/boxes/mod.rs`) with the box key, the verb, the outcome and the error text of a refusal.
- `<entry>` is a key, a fragment of a key, or a title that fits exactly one live entry (`read::resolve`).
- Agent-facing text states the current situation only: no "no longer", "formerly", "was" (`src/prompts/README.md` rule 9).
- A negative result names its scope (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`).
- Run in a linked worktree `feat/box-core-part-2-<date>`: targeted tests per commit (`scripts/with-slot.sh cargo test <filter>`), the gate once at integration on the branch rebased onto `experiments` (`docs/RELEASE.md`). Nothing is pushed.

## Review Focus

Input classes the spec implies and no single task would think of. The task that owns each carries its test.

1. A write from a linked worktree, or with `--project` pointing at one: `doc` resolves the box to the main checkout and forks the file into the worktree. `refuse_box_write_in_a_worktree` (`src/tools/memory/intent.rs:407`) refuses it on the memory route; the CLI route must too. (Task 2, 3, 4)
2. The JSON that `residuals add` and `horizon add` take today (`entry_kind`, `title`, `body`, `status`, `fields`): every caller of `codescout box residuals add < entry.json` must work unchanged on the core `add`. (Task 2)
3. A new title that matches an archived or terminal entry: the core `add` files it (only live entries refuse); the refusal for a live match names the existing entry. (Task 2)
4. `now` on an entry with no `## Now` section adds one; `edit` with `old` found 0 times or more than once refuses and says how many. (Task 3)
5. A box whose catalog row is missing or points at a moved file (the failure of 2026-11-21): the four writes either work or refuse with a text that says the catalog is the cause. (Task 1)
6. A mis-escaped control character in a JSON object, and a `--text` source that is not UTF-8: refused by the grammar of `text_fields`, nothing written. A `--text` source is raw by design: tabs and backslashes in it stay as written. (Task 2)

---

### Task 1: One door for both routes, and a file-based `open_box`

**Files:**
- Modify: `src/memory/intent/boxes.rs` (the `box_*` functions and their tests), `src/tools/memory/intent.rs` (`box_verb`)
- Create: `src/cli/boxes/door.rs`
- Test: `src/memory/intent/boxes.rs` tests, `src/cli/boxes/door.rs` tests

**Interfaces:**
- Produces: `#[async_trait::async_trait] pub trait DocDoor: Send + Sync { async fn call(&self, input: Value) -> Result<Value>; fn root(&self) -> &Path; }` in `src/memory/intent/boxes.rs` (`async_trait`, as `Tool` does, so `&dyn DocDoor` works). Every `box_*` function takes `door: &dyn DocDoor` in place of `doc: &dyn Tool, ctx: &ToolContext`. Same names, same other parameters, same results.
- Produces: `AdapterDoor` (memory route: wraps `Arc<dyn crate::tools::Tool>` and `&ToolContext`) in `src/tools/memory/intent.rs`; `LibrarianDoor` (CLI route: wraps the librarian `doc` tool and `librarian::tools::ToolContext` from `cli::open_ctx`) in `src/cli/boxes/door.rs`.
- Produces: `open_box(door, key) -> Result<BoxInfo>` reads the readme file with `load_collection(door.root(), key)`, not `doc get`.

- [ ] **Step 1: Scout, then write the finding into `## Outcome`.** Read `cli::call::run_recorded_in` and `run_tool` (`src/cli/call.rs` 396-480) and `new.rs:321` (the in-process door `new` uses). Run one `doc create` with `collection: <key>` against a repository whose catalog has no row for the key (a fresh `LIBRARIAN_DB`). Record: does `create` need the row? Does the CLI route take the write lock itself (`run_tool` does) or must `LibrarianDoor` do it once per verb? Decide `LibrarianDoor::call` records a `call:doc` row or not; the recommendation is no row, because the `call:box` row of the verb is the record.
- [ ] **Step 2: Write the failing test** `open_box_reads_the_readme_when_the_catalog_has_no_row_for_the_key` in `src/memory/intent/boxes.rs`: a fixture box on disk, a catalog with the key missing; `open_box` returns the box's `entry_kinds`, `fields`, `statuses` and `dir`. A second test, `open_box_of_a_key_that_is_no_box_names_the_kinds_it_found`, keeps the existing refusal text.
- [ ] **Step 3: Run it to see it fail.** `scripts/with-slot.sh cargo test --lib -- memory::intent::boxes::` — FAIL (`open_box` still calls `doc get`).
- [ ] **Step 4: Introduce `DocDoor`; port `box_add`, `box_edit`, `box_now`, `box_close`, `box_list`, `box_query`, `live_entries`, `find_entry`, `open_box`** to it. Mechanical for the call sites; the tests build the door from the fixture's `doc` and `ctx` with one helper, so no test body changes. `open_box` builds `BoxInfo` from `LoadedCollection` (`dir`, `schema()`), keeping the `BoxInfo` fields.
- [ ] **Step 5: Implement `AdapterDoor` and `LibrarianDoor`;** `box_verb` builds the first. `LibrarianDoor::root()` is the project root the CLI resolved.
- [ ] **Step 6: Run the box tests of both routes.** `scripts/with-slot.sh cargo test --lib -- memory::intent::boxes:: tools::memory::` — PASS, and no test body outside the new helper changed.
- [ ] **Step 7: Commit** `refactor(box): the box functions run on one DocDoor, and open_box reads the readme file`.

### Task 2: Core `add`

**Files:**
- Create: `src/cli/boxes/write.rs` (the write verbs; Task 3 and 4 extend it)
- Modify: `src/cli/boxes/core.rs` (`CORE`, `CARD`), `src/cli/boxes/mod.rs` (`show` refuses a write verb in the sync path; `run` and a `make_run`-style async path run it), `src/cli/boxes/names.rs` if the script guard lists core names by hand
- Test: `src/cli/boxes/write.rs` tests; `tests/cli_box.rs` (real binary)

**Interfaces:**
- Consumes: `DocDoor`, `LibrarianDoor` (Task 1); `read::{rows, resolve}`; `text_fields::{check_stdin_use, read_source, apply_text, find_control_escape, guard_refusal, TextArg}`; `commit::commit_new_entries(root, dir, schema, key, verb, run: &VerbRun)`.
- Produces: `pub async fn add(root: &Path, key: &str, args: &[String], json: bool, stdin: &mut dyn Read) -> Result<Outcome>` in `write.rs`. It is async because the door is. **Dispatch follows `new`:** `evaluate` (`show` in `mod.rs`) is sync, so for a write verb it returns a `not_done` that says the write runs in `run`, as it does for `(Some("new"), Some(_))`; `run` sends a write verb to an async `make_run`-style path, which calls `write::add(...).await` and shares the tail (usage row, print, exit) with every other answer. Read `run`, `make_run` and `new::create` first and copy their shape. Tasks 3 and 4 add their verbs to the same path.
- Input grammar: `--title T`, `--kind K`, `--status S`, `--text <field> <source>`, `--encoded`, or one JSON object as the first argument or on stdin. The object accepts `entry_kind` or `kind`, `title`, `body`, `status`, `fields` (sent as `extra` to `doc create`). `kind` may be left out when the box declares exactly one entry kind.

- [ ] **Step 1: Write the failing tests** in `write.rs` (temp repo as `Repo` in `mod.rs` tests, a fake door that records its input):
  - `add_files_one_entry_and_prints_its_key` — `--title "Cache policy" --kind finding --text body -` with stdin `b\n`: the door got `{"action":"create","collection":"k","kind":"finding","title":"Cache policy","body":"b\n"}`; stdout is the key; exit 0.
  - `add_takes_the_json_that_the_residuals_add_script_takes` — `{"entry_kind":"residual","title":"T","body":"b","status":"open","fields":{"direction":"box"}}` gives `extra` `{"direction":"box"}` and `status` `open`. (Review Focus 2)
  - `add_refuses_a_live_entry_with_the_same_normalised_title_and_names_it` — `  cache   POLICY` against `Cache policy!`; no door call; stdout starts `NOT DONE — `; exit 2.
  - `add_files_a_title_that_only_an_archived_or_terminal_entry_has`. (Review Focus 3)
  - `add_without_a_kind_in_a_box_with_two_kinds_lists_them`; `add_without_a_kind_in_a_box_with_one_kind_uses_it`.
  - `add_refuses_a_mis_escaped_json_object_and_a_non_utf8_text_source_and_writes_nothing`. (Review Focus 6)
  - `add_in_a_linked_worktree_is_refused_naming_the_main_checkout`. (Review Focus 1)
  - `add_commits_the_new_entry_when_the_readme_says_commit_new_entries_and_only_then`.
  - `a_core_write_is_recorded_as_a_call_box_row_with_its_verb` — through the dispatcher (`record_box_run`): the row's `input.verb` is `add`, the key is the box's, and a refusal puts its reason in the row. Task 3 and 4 add the same assertion for `now`, `edit` and `close`.
- [ ] **Step 2: Run them to see them fail.** `scripts/with-slot.sh cargo test --lib -- cli::boxes::write::` — FAIL (no module).
- [ ] **Step 3: Implement `add`** in `write.rs`. The duplicate check runs over `read::rows(&loaded)` with `normalise`, live rows only. `commit_new_entries` takes a `&VerbRun`: build one by hand with `created` = the new entry's repo-relative path (read `VerbRun` in `run_verb.rs`). Reuse the worktree test of `refuse_box_write_in_a_worktree` through a function both routes call; move it next to `DocDoor` rather than copying it. The write lock is taken once per verb run, as Step 1 of Task 1 decided.
- [ ] **Step 4: Add `add` to `CORE`** with usage `codescout box <key> add [--title T] [--kind K] [--status S] [--text FIELD SOURCE] [JSON]` and one summary line. **Rewrite `CARD` compactly:** it is 771 bytes today (limit 800), with one `codescout box <key> <verb>` prefix per line, so four more verbs do not fit. Print the prefix once (`codescout box <key> <verb>:`), then one short line per verb, then the three input forms (JSON object as first argument or on stdin; `--text <field> <source>` for a raw body; `--encoded` for JSON a program made), then the meaning of exit 2. The card must keep naming every `CORE` verb and stay at most 800 bytes after Task 4 too; Tasks 3 and 4 add one short line each. The `build the dispatch` change is the one Step 3 names (async path), not an edit of the `not built` arm.
- [ ] **Step 5: Write the real-binary test** `core_add_files_an_entry_in_residuals_and_commits_it` in `tests/cli_box.rs`: a scratch repository with a `commit: new-entries` readme, one `add` run, one commit that holds only the new file.
- [ ] **Step 6: Run `cli::boxes::` and `cli_box`.** PASS. Commit `feat(box): codescout box <key> add files an entry in the binary`.

### Task 3: Core `now` and `edit`

**Files:**
- Modify: `src/cli/boxes/write.rs`, `src/cli/boxes/core.rs`, `src/cli/boxes/mod.rs`
- Test: `src/cli/boxes/write.rs` tests; `tests/cli_box.rs`

**Interfaces:**
- Consumes: `box_now(door, box_key, subject, content)`, `box_edit(door, box_key, subject, old, new)` (Task 1 signatures); `read::resolve`.
- Produces: `pub fn now(...)`, `pub fn edit(...)` in `write.rs`, same parameter shape as `add`. `now <entry> --text body -` or `{"text": "..."}`; `edit <entry> --old T --new T`, or the JSON `{"old":…,"new":…}`.

- [ ] **Step 1: Write the failing tests:**
  - `now_replaces_the_now_section_and_prints_the_commit_line` — the printed line is `git add -- <path> && git commit -m <msg> -- <path>`, one line, with the entry's repo-relative path; the file changed; nothing is staged.
  - `now_adds_the_section_to_an_entry_that_has_none`. (Review Focus 4)
  - `edit_replaces_one_occurrence`; `edit_with_old_found_zero_times_refuses_and_says_so`; `edit_with_old_found_twice_refuses_and_says_how_many`. (Review Focus 4)
  - `now_and_edit_name_the_candidates_when_the_entry_fits_two_live_entries` (the `read::resolve` tie text passes through).
  - `now_in_a_linked_worktree_is_refused`. (Review Focus 1)
- [ ] **Step 2: Run to see FAIL.** `scripts/with-slot.sh cargo test --lib -- cli::boxes::write::` — FAIL.
- [ ] **Step 3: Implement `now` and `edit`** over `resolve` and `box_now`/`box_edit`. The commit line is one line, `git add -- <path> && git commit -m <msg> -- <path>`, built by `commit_line` in `write.rs`; `.codescout/scripts/frictions/admit.py` (named `promote.py` until `experiments` `8f9748106`) prints the same two commands on two lines (`git add -- {path}` and `git commit -m "..." -- {path}`), so the guards see the same form from both.
- [ ] **Step 4: Add both to `CORE`; add their lines to `CARD`.** 800-byte test stays green.
- [ ] **Step 5: Run, then commit** `feat(box): core now and edit`.

### Task 4: Core `close`

**Files:** as Task 3.

**Interfaces:**
- Consumes: `box_close(door, box_key, subject, status, content)`. It accepts only a status the readme declares `terminal`.
- Produces: `pub fn close(...)` in `write.rs`; `close <entry> <status> [--text reason -]`.

- [ ] **Step 1: Write the failing tests:** `close_moves_an_entry_to_a_terminal_status_with_the_reason_and_prints_the_commit_line`; `close_refuses_a_status_the_box_does_not_declare_terminal_and_lists_the_terminal_ones`; `close_of_an_entry_already_terminal_refuses_and_names_its_status`; `close_in_a_linked_worktree_is_refused`.
- [ ] **Step 2: Run to see FAIL.** **Step 3: Implement.** **Step 4: `CORE` and `CARD`.** **Step 5: Run, commit** `feat(box): core close`.

### Task 5: `find --meaning`

**Files:** Modify `src/cli/boxes/read.rs` (`FindArgs`, `find_args`, `find_in`), `src/cli/boxes/core.rs` (usage of `find`). Test: `read.rs` tests.

**Interfaces:**
- Consumes: `live_entries(door, bx, Some((query, limit)))`, which asks `doc find` with `semantic` (Task 1 port).
- Produces: `--meaning` on `find`: the entries the semantic index ranks, one line each (key, status, title).

- [ ] **Step 1: Write the failing tests:** `find_meaning_ranks_through_the_door_and_prints_key_status_title`; `find_meaning_without_a_librarian_says_what_was_searched_and_that_nothing_was` (names its scope: the box, `semantic`, no index); `find_without_meaning_never_calls_the_door` (a door that panics).
- [ ] **Step 2: Run to see FAIL. Step 3: Implement** (the folder path of part 1 stays the default). **Step 4: Run, commit** `feat(box): find --meaning asks the semantic index`.

### Task 6: `codescout.box.add|now|edit|close` for Python verbs

**Files:** Modify `src/cli/py/codescout.py`; Test: the pytest file that holds the existing `codescout.box.dir`/`key` tests (find it with `grep -rn "box.key" tests/`).

**Interfaces:**
- Produces: `codescout.box.add(**fields) -> str` (the new key), `now(entry, text)`, `edit(entry, old, new)`, `close(entry, status, text=None)`. Each runs `codescout box <key> <verb>` with the input on stdin, returns the key or raises `codescout.CodescoutError` with the `NOT DONE` reason.

- [ ] **Step 1: Write the failing tests** (a stub `codescout` binary, as the existing helper tests do): one per function, plus `add_raises_with_the_not_done_reason_on_exit_2`.
- [ ] **Step 2: Run** `python3 -m pytest <file> -q` — FAIL. **Step 3: Implement.** **Step 4: Run — PASS. Commit** `feat(box): codescout.box.add, now, edit and close run the core`.

### Task 7: Remove the two `add.py` copies

**Files:** Delete `.codescout/scripts/residuals/add.py`, `.codescout/scripts/horizon/add.py`, `tests/test_box_residuals_add.py`, `tests/test_box_horizon_add.py`. Modify the readmes of `residuals` and `horizon` (the `add` line of Verbs), and every doc that cites the files (find them with `grep -rn "scripts/residuals/add.py\|scripts/horizon/add.py" docs src tests`).

- [ ] **Step 1: Map each case of the two test files to a Task 2 test** in a table in `## Outcome`. A case with no core twin gets a core test first; do not delete a case that has none.
- [ ] **Step 2: Run the real binary on both boxes:** file one entry in a scratch copy of each box. The residuals box declares `commit: new-entries`; confirm the commit holds one file.
- [ ] **Step 3: Delete the files, fix the citations, run `audit_doc_refs`** (`librarian(action="audit_doc_refs")`) — no new stale reference.
- [ ] **Step 4: Run `cli::boxes::`, `cli_box`, Python tests. Commit** `refactor(box): residuals and horizon file entries with the core add`.

### Task 8: The teaching pass

**Files:** Modify the readmes of the six boxes (`albert-feedback`, `context-migration`, `frictions`, `horizon`, `residuals`, `work-streams`), `.codescout/harness.md`, `.codescout/system-prompt.md`, `src/prompts/` sources only if one names the core (check `src/prompts/README.md` first; bump `ONBOARDING_VERSION` only for the slices it names).

- [ ] **Step 1: Measure first.** Print the body size of each readme (bytes after the frontmatter). Part 1 recorded `frictions` at 11.4 KB.
- [ ] **Step 2: Per readme, remove what the core says** (the verb list, the input forms, the declarations the open view prints) and keep rules and own verbs. Coordinate: `frictions` and `albert-feedback` text belongs to session `764cde1f`; send a notice before editing those two and edit them last.
- [ ] **Step 3: Name the core in `harness.md` and `system-prompt.md`.** Run the three prompt gates part 1 ran (`prompt_surfaces_reference_only_real_tools`, `reader_docs_contain_no_retired_call_forms`, `claude_md_stays_within_its_byte_budget`).
- [ ] **Step 4: Verify.** `codescout box <key>` for each box; the first 1,900 bytes hold the core, the schema and the own verbs (as part 1 measured). Commit per box group.

### Task 9: The readme budget finding of `check`

**Files:** Modify `src/cli/boxes/check.rs` (`Findings`, `findings`, `render_text`); Test: `check.rs` tests.

**Interfaces:** `Findings` gains `readme_over_budget: Option<usize>` (the body bytes) printed as a finding, with the limit 2,000 as a `const README_BODY_BUDGET: usize = 2000;`. It goes **after** Task 8, so no box is red when it lands. `Findings` also gains a finding for a box whose key is in `RESERVED_KEYS` (`src/cli/boxes/core.rs`): such a box is unreachable, because `codescout box new` lists templates and the dispatcher takes `help` and `new` first; `scratch` stays reachable until build step 3 gives it a meaning, so it is a note and not a finding (residual `2026-11-21-a-box-whose-key-is-help-new-or-scratch-made-by-a-raw-doc`, folded in at the request of session `150acfa9`, who does not touch `check.rs`). Tests: `a_box_keyed_help_or_new_is_a_finding`, `a_box_keyed_scratch_is_not_a_finding_yet`.

- [ ] **Step 1: Write the failing tests:** `a_readme_body_of_2001_bytes_is_a_finding`; `a_readme_body_of_2000_bytes_is_clean`; `the_finding_is_in_json_and_names_the_size`.
- [ ] **Step 2: Run FAIL. Step 3: Implement. Step 4: Run `codescout box <key> check` on all six boxes — no readme-budget finding on any (a box's own `check.py` exit is reported, not required: `frictions` exits 1 on its own entry data, Ruling 22).** The test names the span it measures: the bytes after the frontmatter's closing `\n---\n`, untrimmed (the open view's `readme_body` trims leading and trailing whitespace, so it shows fewer bytes than this measure). If one stays above 2,000 bytes, it is a finding for its owner; do not raise the limit here. Commit `feat(box): check reports a readme body above 2,000 bytes`.

### Task 10: Integrate

- [ ] **Step 1: Rebase the branch onto `experiments`** (`docs/RELEASE.md` § Integrating a Branch into a Moving `experiments`). **Step 2: `./scripts/gate.sh` once.** **Step 3: Live run** of the four verbs on a scratch box, then on a real one the operator names; write what ran, what differed and what stays open in `## Outcome`. **Step 4: `git merge --ff-only`;** do not push. **Step 5: from the main checkout** (the core writes refuse a linked worktree), close the horizon idea `2026-11-18-one-shared-add-verb-for-every-box` as `adopted` with `codescout box horizon close 2026-11-18-one-shared-add-verb-for-every-box adopted --text reason -` (reason, dated: the box-core spec decides it and the core `add` implements it), run the printed commit line (in a Claude Code Bash call from the main checkout it needs the `cd /home/marius/work/claude/codescout && ` prefix, or `git -C <root> commit …`, or `run_command`: the companion plugin's `git-worktree-guard.mjs` denies a bare `git commit` there; Ruling 31), and check `codescout box horizon check`. Also from the main checkout: add one line to the residual `2026-11-21-a-box-whose-key-is-help-new-or-scratch-made-by-a-raw-doc` with `codescout box residuals now <entry> --text body -` (Ruling 25: `check` reports a box keyed `help` or `new` only through `findings()`; the binary answers `box help` and `box new` before it looks up a box, so no user sees it, and the entry stays open until the root view or a root check marks such a box). Task 10's live run uses the real catalog (an isolated catalog makes `frictions check` print nothing and exit 0), calls `memory(action="list", box=…)` on a box that has closed entries (the answer names what it left out), and **Step 6: from the main checkout, file residuals** with `codescout box residuals add`: M1+M2 (`memory::intent::boxes` depends on `cli::boxes::read`; `linked_worktree` re-derives `CurrentProject`), M4 (an entry-id taking `box_now`/`box_edit`, and a table test tying `lands_elsewhere` to `find_entry`), the `GIT_REDIRECTING_ENV` strip in `commit.rs` `Git::run`, and the `write/rewrite.rs` split.

## Decisions of the operator (2026-11-21)

1. **`memory(box=…)` stays on MCP.** This plan does not remove it, and the wave that makes the core writes live does not either.
2. **One implementation for both routes** (Task 1, `DocDoor`).
3. **The budget finding is a finding** (exit 1), ordered after the diet (Task 9 after Task 8).
4. **Execution: subagent-driven**, in a linked worktree; the final whole-branch review runs on Opus.

## Not verified

- Whether `doc create` needs the catalog row of the key (Task 1, Step 1).
- Whether the write lock belongs to `LibrarianDoor::call` or to the verb (Task 1, Step 1).
- The exact text of `promote`'s commit line (Task 3, Step 3 reads it).
- The pytest file that holds the `codescout.box` helper tests (Task 6 finds it).

## Outcome

### Task 7: the cases of the two `add` test files and the core test that holds each

`tests/test_box_residuals_add.py` and `tests/test_box_horizon_add.py` are the same file twice (a diff shows only the box key, its kinds, field names and example titles), so one row covers a case of both. Core tests are in `src/cli/boxes/write.rs` (`write::tests`, a fake door over a real folder) and `tests/cli_box.rs` (the real binary, real files, a real git repository). A row marked NEW got its core test in this task, before the case was deleted.

| Case of the Python file (both boxes) | Core test that holds the same behaviour | Status |
|---|---|---|
| `test_it_files_one_entry_through_the_door_and_prints_its_key` (the door gets `collection`, `kind`, `title`, `extra`, `body`; stdout is the key) | `add_files_one_entry_and_prints_its_key`, `add_takes_the_json_that_the_residuals_add_script_takes` (`write.rs`); `core_add_files_an_entry_in_residuals_and_commits_it` (`cli_box.rs`, real file and real commit) | covered |
| `test_a_status_goes_through_and_none_is_not_invented` | `add_takes_the_json_that_the_residuals_add_script_takes` (status `open` reaches the door); `add_files_one_entry_and_prints_its_key` (the exact door input has no `status` key); `core_add_files_an_entry_in_residuals_and_commits_it` (`status: open` in the file, not the initial `new`) | covered |
| `test_a_live_entry_with_the_same_title_is_refused` (title compared after case, punctuation and spacing) | `add_refuses_a_live_entry_with_the_same_normalised_title_and_names_it` (`write.rs`); `a_core_write_is_recorded_as_a_call_box_row_with_its_verb` (`cli_box.rs`, the second run of the real binary); `box_add_refuses_a_live_entry_with_the_same_normalised_title` (`memory/intent/boxes.rs`) | covered; intentional difference (a): the script asserted a `doc find` filter on the folder, the core reads the folder and calls no `find` |
| `test_the_readme_of_the_stream_is_not_a_duplicate` (`readme.md` of the folder is no entry) | NEW `add_files_a_title_that_only_the_readme_of_the_box_has` (`write.rs`) and `core_add_files_a_title_that_only_the_readme_of_the_box_has` (`cli_box.rs`, the title `Residuals` of the real readme) | NEW; the folder model holds the readme apart from the entries. Neither box folder holds an `index.md` or `statistics.md` (the other two names the script skipped; checked by `ls`) |
| `test_an_archived_entry_with_the_same_title_does_not_block_a_new_one` | `add_files_a_title_that_only_an_archived_or_terminal_entry_has` (an archived entry and a terminal one) | covered for the archived entry; the core also files over a terminal entry (`done`, `wontfix`), which the script refused and no Python case tested: intentional difference (f) |
| contract breaks, parametrised (7 inputs): `not json`; `[1]`; blank `title`; `body` 3; `fields` `[]`; `status` 5 | the list of eight refusals inside `add_takes_the_json_that_the_residuals_add_script_takes` (each asserts exit 2, the `NOT DONE — ` text and no door call) | covered, texts kept |
| contract break: `entry_kind` missing | `add_without_a_kind_in_a_box_with_two_kinds_lists_them`, `add_without_a_kind_in_a_box_with_one_kind_uses_it` (`write.rs`); `core_add_refuses_what_the_box_does_not_declare_and_writes_nothing` (`cli_box.rs`, the fixture `residuals_box`, which declares two kinds; the real `residuals` box declares five) | intentional difference (b): `kind` is optional when the box declares exactly one kind; with several (both real boxes declare five) the core refuses and lists them |
| `test_a_failure_of_the_door_is_a_refusal_not_a_traceback` (`CodescoutError` becomes `NOT DONE — codescout failed: …`) | NEW `add_words_a_refusal_of_the_door_as_not_done_and_files_nothing` (`write.rs`: a refusal with message and hint, and a plain failure, text and `--json`); `core_add_refuses_what_the_box_does_not_declare_and_writes_nothing` and `core_add_names_the_closed_entry_that_holds_the_key_of_the_new_one` (`cli_box.rs`, the real `doc`) | NEW; intentional difference (c): the core prints the message of `doc` and its hint, with no `codescout failed: ` prefix, and names what the box declares |
| `test_an_answer_without_a_key_is_a_refusal` | NEW `add_prints_the_key_of_the_new_file_when_the_answer_of_the_door_names_none` (`write.rs`) | NEW; intentional difference (d): the core prints the key of the new file's name and exits 0, because the entry exists (the script printed `NOT DONE` for an entry it had created) |
| `test_..._takes_the_body_raw_from_stdin_with_text` (head JSON as the argument, `--text body -`; tab, backslash and CRLF stay) | `add_takes_the_json_that_the_residuals_add_script_takes` (head plus `--text body -` with `C:\temp`); `add_files_one_entry_and_prints_its_key` (tab, CR and LF reach the door as written) | covered |
| `test_..._refuses_a_mis_escaped_body` (`C:\temp\new` written by hand in JSON) | `add_refuses_a_mis_escaped_json_object_and_a_non_utf8_text_source_and_writes_nothing` (first argument and stdin; the `/body` path and `--text body -` in the answer; `--encoded` lets it through) | covered |
| `test_..._refuses_an_unexpected_argument` (`--encode`) | the `payload, --encode` row of the refusal list in `add_takes_the_json_that_the_residuals_add_script_takes` | covered |

Core behaviour with no Python case, pinned now: `add_refuses_a_key_the_entry_does_not_have_and_names_the_keys_it_has` (`write.rs`) and the `source` row of `core_add_refuses_what_the_box_does_not_declare_and_writes_nothing` (`cli_box.rs`).

Intentional differences, for the controller and the operator (the core is the contract; each is stricter or clearer, none loses a write):

- (e) **An unknown top-level key is refused.** `add.py` read only `entry_kind`, `title`, `body`, `status`, `fields` and ignored the rest; the core answers ``NOT DONE — `source` is not a key of an entry; the keys are: entry_kind (or kind), title, body, status, fields``. A caller that sent `source` at the top level had it dropped without a word; it now learns that `source` belongs in `fields`. The `call:box` rows of the real callers (11) hold only `entry_kind`, `title`, `status`, `fields`.
- (f) **A terminal entry with the same title does not block a new one.** `add.py` took its titles from `doc find`, which hides archived rows and shows terminal ones (`live_titles` over `find_iter`), and refused a title that any shown entry had, a `done` or `wontfix` one included; its tests covered an archived entry only. The core compares the title with the live entries of the box and files over a closed one (`add_files_a_title_that_only_an_archived_or_terminal_entry_has`, `write.rs`).
- (a)-(d) above.

Real-binary run of the core `add` on scratch copies of both boxes, and the `check` of each after the scripts were deleted, are in `.superpowers/sdd/2026-11-21-box-core-part-2-writes/task-7-report.md`.

### Task 10: integration (Steps 1-3; the merge and Steps 4-6 wait for the operator)

**What ran.**

- **Rebase** (Step 1) of the 38 commits onto `experiments` `d91d550eb`, then once more onto `d2e586523` after the first gate (that delta touched code: `src/librarian/tools/mv.rs`, `src/memory/`, `src/tools/memory/`, `src/prompts/`). The second rebase had no conflict. `git cherry -v` lists every commit with `+`. The first rebase had four conflicts: `tests/cli_box.rs` (the peer's `box_command` helper beside this branch's `boxed_at_with`: both are kept, as `box_command_with` and `boxed_at_with`), `docs/TAXONOMY.md` twice (this branch's FR-N row beside the peer's BUG row for the bugs box, `58b761cd5`), and the frictions readme (this branch's short body with the peer's rename of the verb `promote` to `admit`, `8f9748106`). The rename also reached three texts of this branch, which are now fixed: `docs/trackers/frictions/entry-template.md`, the TAXONOMY FR-N row, and a comment in `tests/test_box_frictions_schema.py`. The plan's Task 3 Step 3 names `admit.py`. Peer `1e35fbe76` moved `RESERVED_KEYS` to `new.rs`, so `check.rs` imports `super::new::RESERVED_KEYS`. This change is folded into the Task 9 commit, so that every commit compiles. The batched-commits rename (`commit_new_entries` to `CommitMode`) is not on `experiments`: no reader changed.
- **Gate** (Step 2). Targeted tests first: lib `cli::boxes:: memory::intent::boxes:: tools::memory::` 503 passed, `cli_box` 89 passed, Python box tests 318 passed. The first `./scripts/gate.sh` exited 1 with two failures. (a) `result_caps::every_cap_constant_is_classified` failed because `README_BODY_BUDGET` (Task 9) had no `cap-class` line. This branch's fix gives it `NOT_A_CAP`. (b) `prompts::guide_index::tests::every_section_of_a_declaring_topic_is_reachable` failed on the section "Key citations — the move rewrites them". That red came from a peer (`dac695397`) and is fixed on `experiments` by `3ac102560`. This branch touches neither file. After the rebase onto `d2e586523`, the second gate run exited 0: FMT 0, CLIPPY 0, LEAN 12,455 passed (64 skipped), DEFAULT 12,553 passed (69 skipped), doc tests green, Python light lane 2,392 passed (7 skipped). It took 544 s.
- **Live run** (Step 3). The binary was built at the gated tip and run in one call, in a throwaway repository with two boxes: `alpha` declares `commit: new-entries` and has two kinds, `beta` has neither. The transcript is in the SDD ledger's `task-10-report.md`.
  - `add` in JSON form and in `--text body -` form: one commit each, holding one file. Tabs and backslashes stay raw. In `beta`, `add` makes no commit and leaves the entry untracked.
  - `now`, `edit` and `close` each print one `git add -- … && git commit -m … -- …` line. Running that line made one commit holding that one file. This includes the untracked `beta` entry, which the line adds first.
  - `find <text>` reads the folder. `find --meaning` with no embedder refuses and names its scope: the query, the box and its folder, and that no index answered.
  - Every refusal was `NOT DONE — …` with exit 2, and none wrote a file or made a commit. Refused cases: an unknown box, an unknown entry for `now`, `edit` and `close`, an unknown top-level JSON key, a live title, a missing kind, `old` not found, a status that is not terminal, an entry already closed, a held `.codescout/write.lock` (the refusal names the holder) for `now`, `add`, `close` and `edit`, and a linked worktree for `add` and `now`. In the worktree, `find` still reads.
  - `codescout box <key> check` ran with the real catalog (`~/.local/share/librarian/catalog.db`) on the six boxes and on the new `bugs` box.

| box | body bytes | budget finding | exit |
|---|---|---|---|
| albert-feedback | 1,981 | no | 0 |
| context-migration | 1,126 | no | 0 |
| frictions | 1,990 | no | 1: its own `check.py`, "`2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a` is fixed-verified and has no FR-N" (Ruling 22: owner data). With the real catalog the finding shows; Task 9's exit 0 came from an empty catalog |
| horizon | 1,965 | no | 0 |
| residuals | 1,832 | no | 0 |
| work-streams | 1,457 | no | 0 |
| bugs (peer box, landed after Task 9) | 2,319 | **yes** | 1 |

- **MCP route.** The MCP server that a session reaches runs the installed binary, not this branch, so the live call would not test this code. The lib test `tools::memory::tests::intent::with_a_doc_tool::list_with_a_box_counts_the_closed_entries_it_leaves_out` passed in both test lanes of the gate. It runs `memory(action="list", box=…)` on a box with closed entries and asserts `not_listed`.

**What differed from the plan.**

- The plan names six boxes. `experiments` now has a seventh, `bugs` (`58b761cd5`), and its readme body of 2,319 bytes is a budget finding: `codescout box bugs check` exits 1 once this branch merges. By Task 9, the finding belongs to the box's owner, and this branch did not raise the limit or edit the readme.
- The gate ran twice. A peer red and a gap of this branch made the first run red, and `experiments` moved with code between the two runs.
- An input refusal comes before the lookup of the box. `codescout box nosuch add --title x` (no body) answers "`body` is missing or empty", and `now` with no text answers "no text was given". With a valid input, the unknown box is named.

**What stays open.**

- Step 4, `git merge --ff-only`, waits for the operator. `experiments` moved again after the gate, to `f4005fa83`. That delta touches `src/librarian/` (`6ec445696`) and no file of this branch, and `git merge-tree` reports it clean. `docs/RELEASE.md` step 5 still asks for a rebase and a gate before the fast-forward.
- Steps 5 and 6 run from the main checkout after the merge: the horizon idea, the reserved-key residual line and the residuals of the final review.
- The owner of the bugs box decides on its readme budget.
- Ruling 15 (close of a closed entry: the CLI refuses, MCP re-closes) is the operator's either/or.
