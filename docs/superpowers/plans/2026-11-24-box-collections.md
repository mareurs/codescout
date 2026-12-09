# Box collections Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A box becomes a folder `docs/boxes/<box>/` of collections addressed `<box>/<collection>`; lifetime, end and archive become readme or frontmatter properties; `codescout box migrate` moves any repository to the new layout.

**Architecture:** The path shape stays a pure function (`place`) over `docs/boxes/<box>/<collection>/<entry>.md`. One resolver turns a target (an address or a unique bare name) into a collection folder, and every loader goes through it. The migration is a pure planner (`relayout`) plus a CLI that applies it with `git mv`, so it can run again.

**Tech Stack:** Rust (codescout binary, `clap`, `regex` without look-around, `git2` / `git` subprocess as the code already does), Python verbs through `codescout py`.

**Spec:** `docs/superpowers/specs/2026-11-24-box-collections-design.md` (read "The design", "Names and keys", "Constraints" and "Release order" before any task).

## Global Constraints

- Root of the new layout: `docs/boxes` (`BOXES_DIR`). Old layout: `docs/trackers/{ledgers,streams,temp}/<key>/readme.md`.
- Address: `<box>/<collection>`, both plain names (`^[a-z0-9]+(-[a-z0-9]+)*$`). A bare collection name resolves only when exactly one box holds it.
- Readme keys: box readme `<box>`, collection readme `<box>-<collection>`. Entry keys unchanged.
- Collection readme keys added: `lifetime: ledger | stream` (required), `ended: <YYYY-MM-DD>` (stream only). Entry frontmatter key added: `archived: <YYYY-MM-DD>`.
- One `Lifetime` enum: `Ledger`, `Stream`. `Lifecycle` (with `Temp`) and `Lifetime::Scratch` go.
- Verbs: `.codescout/box/scripts/<box>/<collection>/<verb>.py`, tests in `.../tests/`, state `.codescout/box/state/<box>/<collection>/`. Root verbs stay `.codescout/box/scripts/<verb>.py`.
- `CODESCOUT_BOX_KEY` carries the address `<box>/<collection>`.
- No reading of both layouts; the old layout is refused with: `NOT DONE — the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first`.
- A write never guesses its target: an ambiguous bare name or kind refuses and lists every address.
- Agent-facing prompt text states the current situation only, no history (CLAUDE.md, "Prompt Surface Consistency").
- Work in a linked worktree; targeted tests per commit (`scripts/with-slot.sh cargo test ...`), `./scripts/gate.sh` once at integration (Task 14).
- Do not rebuild the installed binary (`./scripts/rb.sh`) or restart `/mcp` before the claude-plugins Stop hook branch `feat/hook-box-dir-20261124` is installed (its owner's request).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A folder under `docs/boxes/` whose name is not a plain name (`Bad_Name`, `.hidden`) → a placement problem that `check` reports; no panic, no silent skip. Test in Task 3.
2. Two boxes each hold `inbox`, and an agent runs `codescout box inbox add ...` → refusal listing `quality/inbox` and `runtime/inbox`, nothing written. Test in Task 5.
3. A path citation that is a prefix of a longer name (`docs/trackers/ledgers/bugs-old/x.md`, `docs/trackers/ledgers/bugsy`) or sits in a fenced code block → only exact folder-boundary matches are rewritten; fenced blocks are rewritten too (they are citations an agent copies). Test in Task 9.
4. A late branch adds `docs/trackers/ledgers/bugs/2026-12-01-x.md` after the migration commit → a second `migrate --apply` moves it into `docs/boxes/quality/bugs/` and rewrites its citations; a third run says nothing is left. Test in Task 10.
5. A verb calls `codescout.box.add(...)`, which re-enters the CLI with `$CODESCOUT_BOX_KEY` = `quality/bugs` → the CLI accepts the address as a key. Test in Task 5.

---

### Task 1: `codescout box --json` gives `dir` and `hot_cap` per collection (release A)

Ships alone, before every other task, on the current layout. claude-plugins' hooks depend on it.
Do it on its own short branch from `experiments` and merge it there first; the rest of the plan
runs in a linked worktree on a branch that starts after that merge.

**Files:**
- Modify: `src/cli/boxes/open.rs` (`CollectionLine` ~line 387, `collections` ~409, `root_json` ~888)
- Test: `src/cli/boxes/open.rs` (`mod tests`)

**Interfaces:**
- Produces: each item of `collections` in `codescout box --json` is `{key, lifecycle, hot, problem, unread, summary, dir, hot_cap}`; `dir` is the repo-relative collection folder (`LoadedCollection.dir`), `hot_cap` is `schema.hot_cap` (`null` when unset, or when the collection cannot be loaded; `dir` is then the folder that failed).

- [ ] **Step 1: Write the failing test** `root_json_items_carry_dir_and_hot_cap`: a repo with `docs/trackers/ledgers/a/readme.md` (`hot_cap: 5`) and `docs/trackers/streams/b/readme.md` (no `hot_cap`); assert item `a` has `"dir": "docs/trackers/ledgers/a"`, `"hot_cap": 5`, item `b` has `"hot_cap": null`.
- [ ] **Step 2: Run it, expect FAIL** (`scripts/with-slot.sh cargo test --lib root_json_items_carry_dir_and_hot_cap`).
- [ ] **Step 3: Add `dir: String` and `hot_cap: Option<u32>` to `CollectionLine`; fill them in `collections`; emit them in `root_json`.** Text output unchanged.
- [ ] **Step 4: Run the test and the open.rs tests, expect PASS.**
- [ ] **Step 5: Commit** `feat(box): box --json gives each collection its dir and hot_cap`. Release A is cut from this commit (operator, `docs/RELEASE.md`).

---

### Task 2: Address and readme keys (identity)

**Files:**
- Create: `src/librarian/lifecycle/address.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (declare module), `src/librarian/lifecycle/layout.rs` (add `BOXES_DIR`), `src/librarian/identity/key.rs` (`key_of`, ~line 127)
- Test: `src/librarian/lifecycle/address.rs`, `src/librarian/identity/key.rs`, `src/librarian/identity/gate.rs`

**Interfaces:**
- Produces:
  - `pub const BOXES_DIR: &str = "docs/boxes";` in `layout.rs`
  - `pub struct Address { pub box_key: Key, pub collection: Key }` (`Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash`), `Display` = `"{box}/{collection}"`
  - `impl Address { pub fn dir(&self) -> String /* docs/boxes/<box>/<collection> */; pub fn readme_key(&self) -> Key /* <box>-<collection> */ }`
  - `pub enum Target { Address(Address), Bare(Key) }` and `pub fn parse_target(s: &str) -> Result<Target, String>`: one `/` → `Address`, none → `Bare`; anything else (two `/`, empty part, a part that is not a plain name) → `Err` with the reason.
  - `key_of("docs/boxes/<b>/<c>/readme.md")` = `<b>-<c>`; `key_of("docs/boxes/<b>/readme.md")` = `<b>` (the existing folder-index rule); every other path unchanged.

- [ ] **Step 1: Write failing tests**
  - `parse_target_reads_an_address_and_a_bare_name`: `"quality/bugs"` → `Address{quality,bugs}`; `"bugs"` → `Bare(bugs)`; `"a/b/c"`, `"/b"`, `"a/"`, `"A/b"` → `Err`.
  - `address_dir_and_readme_key`: `Address{quality,bugs}.dir() == "docs/boxes/quality/bugs"`, `.readme_key() == "quality-bugs"`.
  - `a_collection_readme_under_docs_boxes_takes_box_dash_collection`: `key_of("docs/boxes/quality/bugs/readme.md") == "quality-bugs"`; `key_of("docs/boxes/quality/readme.md") == "quality"`; `key_of("docs/boxes/quality/bugs/2026-11-24-x.md") == "2026-11-24-x"`; `key_of("docs/research/readme.md") == "research"`.
  - In `gate.rs`: `a_box_readme_and_its_same_named_collection_do_not_collide` (`docs/boxes/bugs/readme.md`, `docs/boxes/bugs/bugs/readme.md` → no problem) and `a_joined_readme_key_collision_is_a_duplicate` (`docs/boxes/a-b/c/readme.md` and `docs/boxes/a/b-c/readme.md` → one `DuplicateKey` for `a-b-c`).
- [ ] **Step 2: Run them, expect FAIL.**
- [ ] **Step 3: Implement `address.rs`, `BOXES_DIR`, and the `key_of` rule** (a folder index whose components are exactly `docs`, `boxes`, `<b>`, `<c>`, `readme.md` joins `<b>-<c>` and goes through `Key::checked`).
- [ ] **Step 4: Run them, expect PASS**, plus `cargo test --lib identity`.
- [ ] **Step 5: Commit** `feat(lifecycle): the address box/collection, and readme keys below docs/boxes`.

---

### Task 3: `lifetime` and `ended` in the schema; one `Lifetime` enum

The path layout is still the old one in this task; readmes gain `lifetime`.

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`SCHEMA_KEYS` L239, `parse_schema` L546, `CollectionSchema` L93, `SchemaError` L162), `src/librarian/lifecycle/layout.rs` (remove `Lifecycle::requires_exit`), `src/librarian/lifecycle/collection.rs` (`collection_readme` L365), `src/librarian/lifecycle/tree.rs` (L229), `src/librarian/lifecycle/checks.rs` (L325, L358-359), `src/cli/boxes/templates.rs` (`Lifetime` L38-71, `parse` L120-163), `src/librarian/tools/create_lifecycle.rs` (L495), `src/librarian/tracker_migration/plan.rs` (L1097, L1104)
- Modify (fixtures): every test helper or fixture string that writes a collection readme gains `lifetime: ledger` or `lifetime: stream` (start from `grep -rn "kind: collection" src tests`).
- Test: `src/librarian/lifecycle/schema.rs`, `src/cli/boxes/templates.rs`

**Interfaces:**
- Produces:
  - `pub enum Lifetime { Ledger, Stream }` in `schema.rs` (`Clone, Copy, Debug, PartialEq, Eq, Hash`) with `pub fn name(self) -> &'static str` (`"ledger"|"stream"`), `pub fn from_name(s: &str) -> Option<Lifetime>`, `pub fn requires_exit(self) -> bool` (`Stream`).
  - `pub const KEY_LIFETIME: &str = "lifetime"; pub const KEY_ENDED: &str = "ended";`
  - `pub const SCHEMA_KEYS: [&str; 19]`: `KEY_LIFETIME` first, `KEY_ENDED` right after `KEY_EXIT_WHEN`, the rest in today's order.
  - `CollectionSchema` gains `pub lifetime: Lifetime, pub ended: Option<NaiveDate>`.
  - `pub fn parse_schema(fm: &Frontmatter) -> Result<CollectionSchema, Vec<SchemaError>>` (no lifecycle argument).
  - `SchemaError::MissingKey("lifetime")` when absent; `Malformed{key:"lifetime"}` for another value; new `SchemaError::EndedOnLedger` ("`ended` is allowed only on a stream"); `ExitRequired` text becomes "`exit_when` is required for a stream".
  - `pub fn collection_readme(title: &str, extra: &BTreeMap<String, Value>, body: &str) -> Result<String, Vec<SchemaError>>` (no lifecycle; `lifetime` comes in `extra`).
  - `templates.rs` uses `schema::Lifetime`; `take_lifetime` keeps the value in `extra` (it is a schema key) and returns it; `Template.lifetime: Lifetime`.
  - `LoadedCollection` and `CollectionNode` keep their `lifecycle` field in this task (path-derived); Task 4 removes it.

- [ ] **Step 1: Write failing tests**
  - `schema_keys_has_nineteen_keys_and_the_write_keys_come_last` (replaces the 17-key test): `len()==19`, `[0]=="lifetime"`, `[8]=="ended"`, `[13]=="commit"`, `[14]=="template"`, `[15]=="template_version"`, `[16]=="candidate_min"`, `[17]=="entry_cap"`, `[18]=="anchored_kinds"`.
  - `lifetime_is_required_and_read_from_the_readme`: no `lifetime` → `MissingKey("lifetime")`; `lifetime: ledger` + `exit_when` → `ExitRefused`; `lifetime: stream` without `exit_when` → `ExitRequired`; `lifetime: temp` → `Malformed{key:"lifetime"}`.
  - `ended_is_a_date_on_a_stream_only`: stream + `ended: 2026-12-01` → `schema.ended == Some(2026-12-01)`; ledger + `ended` → `EndedOnLedger`; `ended: soon` → `Malformed{key:"ended"}`.
  - `a_template_lifetime_reaches_the_readme`: parsing the built-in `worklog` template gives `Lifetime::Stream`, and the rendered readme holds `lifetime: stream`; a template with `lifetime: scratch` is refused.
- [ ] **Step 2: Run them, expect FAIL.**
- [ ] **Step 3: Implement**, then update every caller of `parse_schema` / `collection_readme` and every readme fixture. `checks.rs` reads `schema.lifetime` (a stream's all-terminal check, a ledger's grace logic). `create_lifecycle::collection_mode` passes `lifetime` from `extra`; when a `doc(create)` caller gives no `lifetime`, the refusal names `lifetime: ledger | stream`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib lifecycle templates tracker_migration create_lifecycle`; expect PASS. Tests that read this repository's own readmes (`census_of_this_repo_under_the_lifecycle_model` in `table.rs`) fail until Task 13 migrates the data: mark them `#[ignore = "needs the migrated layout (Task 13)"]` and list them in the commit body.
- [ ] **Step 5: Commit** `feat(lifecycle): lifetime and ended are readme keys; one Lifetime enum`.

---

### Task 4: The layout `docs/boxes/<box>/<collection>/` in the lifecycle library

**Files:**
- Create: `src/librarian/lifecycle/box_folder.rs`
- Modify: `src/librarian/lifecycle/layout.rs` (`place`, `Placement`, remove `Lifecycle`, `TRACKERS_DIR`, `ARCHIVE_DIR`, `lifecycle_of`, `collection_depth`), `collection.rs` (`LIFECYCLES`, `live_dirs`, `load_collection_in`, `is_live_collection`, `load_collection_dir_in`, `LoadedCollection`, `CollectionLoadError` texts), `tree.rs` (box readmes, `CollectionNode`, `EntryNode.archived`), `naming.rs` (remove `archive_rel_path`), `table.rs` (`archived` from frontmatter), `entry.rs` (`RESERVED` gains `"archived"`), `anchored.rs` (`LIFECYCLES`, `box_dirs`), `scan.rs` (`list_paths` pathspec, `is_tracker_file`), `timeline/load.rs` (L446-452)
- Modify (fixtures): `src/librarian/lifecycle/collection/tests.rs`, `naming.rs` tests, `layout.rs` tests, and every library test that writes `docs/trackers/<lifecycle>/<key>/` → `docs/boxes/<key>/<key>/`.
- Test: `layout.rs`, `box_folder.rs`, `collection/tests.rs`, `tree.rs`

**Interfaces:**
- Consumes: `Address`, `Target`, `parse_target`, `BOXES_DIR` (Task 2); `Lifetime`, `parse_schema(fm)` (Task 3).
- Produces:
  - `pub enum Role { CollectionReadme, Entry }` (unchanged); `pub struct Placement { pub address: Address, pub collection_dir: String, pub role: Role }` (no `lifecycle`, no `archived`, no `collection`: callers use `address.collection`).
  - `pub fn place(rel_path: &str) -> Option<Result<Placement, PlacementError>>`: `None` outside `docs/boxes/`, and for a box readme `docs/boxes/<b>/readme.md`; `Ok` for `docs/boxes/<b>/<c>/readme.md` (`CollectionReadme`) and `docs/boxes/<b>/<c>/<key>.md` (`Entry`); `Err(OutsideCollection)` for a file directly in `docs/boxes/` or in a box folder (not its readme), and for any deeper file; `Err(BadKey)` for a box or collection folder that is not a plain name.
  - `pub fn box_readme_of(rel_path: &str) -> Option<Result<Key, PlacementError>>` (in `box_folder.rs`): `Some` only for `docs/boxes/<b>/readme.md`.
  - `pub struct BoxReadme { pub key: Key, pub title: String, pub summary: Option<String> }` and `pub fn parse_box_readme(key: Key, text: &str) -> Result<BoxReadme, String>` (requires `kind: box` and `title`; only `kind`, `title`, `summary` allowed).
  - `pub fn box_keys(root: &Path) -> Vec<Key>` (folders of `docs/boxes/` with a `readme.md`, sorted) and `pub fn collection_addresses(root: &Path) -> Vec<Address>` (folders `docs/boxes/<b>/<c>/` with a `readme.md`, sorted).
  - `pub fn resolve(root: &Path, target: &str) -> Result<Address, CollectionLoadError>` in `collection.rs`: `Address` → it, if its folder has a readme; `Bare(c)` → the one address whose collection is `c`; `NotFound` / `Ambiguous { key: String, addresses: Vec<Address> }` otherwise.
  - `load_collection(root, target: &str)`, `load_collection_lenient(root, target: &str)`, `is_live_collection(root, target: &str)` keep their signatures and go through `resolve`.
  - `LoadedCollection { pub tree, pub address: Address, pub dir: String, pub template, pub unread }` (`key` and `lifecycle` removed; `schema().lifetime` replaces `lifecycle`).
  - `CollectionNode { pub address: Address, pub dir: String, pub ended: bool, ... }` (`key`, `lifecycle`, `archived` removed; `ended = schema.ended.is_some()`); `EntryNode.archived` is true when the entry's frontmatter has `archived:`.
  - `TreeProblem` gains `BoxReadme { rel_path: String, error: String }` (a box folder with no readme or a bad readme) and `EmptyBox { box_key: Key }`.
  - `scan::list_paths` pathspec becomes `BOXES_DIR`; `is_tracker_file` tests the `docs/boxes/` prefix.

- [ ] **Step 1: Write failing tests**
  - `layout.rs` `readmes_and_entries_under_docs_boxes`: `place("docs/boxes/quality/bugs/readme.md")` → `CollectionReadme`, address `quality/bugs`, dir `docs/boxes/quality/bugs`; `place("docs/boxes/quality/bugs/2026-11-24-x.md")` → `Entry`; `place("docs/boxes/quality/readme.md")` → `None`; `place("docs/trackers/ledgers/bugs/readme.md")` → `None`.
  - `misplaced_files_under_docs_boxes_are_errors`: `docs/boxes/loose.md`, `docs/boxes/quality/loose.md`, `docs/boxes/quality/bugs/sub/x.md` → `OutsideCollection`; `docs/boxes/Bad_Name/bugs/readme.md` and `docs/boxes/quality/Bad_Name/readme.md` → `BadKey` (Review Focus 1).
  - `box_folder.rs` `a_box_readme_needs_kind_box_and_a_title` and `box_keys_and_collection_addresses_list_the_folders`.
  - `collection/tests.rs` `a_bare_name_resolves_when_one_box_holds_it` and `a_bare_name_two_boxes_hold_is_ambiguous_and_names_both` (`Ambiguous.addresses == [quality/inbox, runtime/inbox]`), `an_address_resolves_even_when_the_bare_name_is_ambiguous`.
  - `tree.rs` `an_entry_with_archived_in_its_frontmatter_is_archived` and `an_ended_stream_is_ended_where_it_stands`.
- [ ] **Step 2: Run them, expect FAIL.**
- [ ] **Step 3: Implement**; move fixtures to `docs/boxes/<k>/<k>/` with a box readme `docs/boxes/<k>/readme.md` (`kind: box`, `title: <K>`). Every `archive/` code path in this library goes (0 archived entries exist).
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib librarian::lifecycle librarian::identity`; expect PASS. `cargo check --all-targets` lists the CLI callers Task 5 changes; keep it compiling by mechanical updates (`loaded.key` → `loaded.address`, `placement.collection` → `placement.address.collection`).
- [ ] **Step 5: Commit** `feat(lifecycle): collections live in docs/boxes/<box>/<collection>; archive and end are properties`.

---

### Task 5: The CLI takes an address; verbs nest under the box

**Files:**
- Modify: `src/cli/boxes/names.rs` (`plain_name` L40, `scripts_rel` L63, `live_keys` L173, `a_box_has_the_name` L125), `run_verb.rs` (`run_verb_with` L149, state dir), `mod.rs` (`as_root_verb` L339), `open.rs` (`open_box` L134, `missing_boxes` L473), `write.rs` (`unknown_box` L555, `add` L686, `file` L725), `promote.rs` (`Target::Box` → address), `new.rs` (`check_destinations`, `copy_bundle`), `src/cli/hot_view.rs` (`HotViewArgs.collection` accepts a target), `src/librarian/tools/create_lifecycle.rs` (`entry_mode` L238: `collection` accepts a target), `src/cli/py/codescout.py` (`_Box` L584)
- Modify (fixtures): `tests/cli_box.rs` (`box_with_verb` L234 and every `docs/trackers/...` path), `src/cli/boxes/mod.rs` tests (`Repo::ledger` L998, `entry_with`), `check.rs`, `end.rs`, `promote.rs`, `root.rs` test helpers.
- Test: `src/cli/boxes/names.rs`, `tests/cli_box.rs`

**Interfaces:**
- Consumes: `parse_target`, `resolve`, `Address`, `collection_addresses`, `box_keys` (Tasks 2, 4).
- Produces:
  - `pub fn target_name(s: &str) -> Result<&str, String>` in `names.rs`: what `plain_name` accepts plus one `/` between two plain names; used where a key arrives from the command line.
  - `scripts_rel(Some(address))` = `.codescout/box/scripts/<box>/<collection>`; `scripts_dir(root, Option<&Address>)`; `STATE_DIR` joins `<box>/<collection>`.
  - `live_keys(root) -> BTreeSet<String>` returns box keys and addresses (for the root view and reserved-key checks).
  - Verb environment: `CODESCOUT_BOX_KEY` = `address.to_string()`, `CODESCOUT_BOX_DIR` = collection dir, `CODESCOUT_BOX_STATE` = nested state dir.
  - Python `_Box`: `key()` returns the address; new `box()` (part before `/`) and `collection()` (part after).
  - `doc(create)` `collection` accepts an address or a unique bare name.

- [ ] **Step 1: Write failing tests**
  - `names.rs` `target_name_takes_one_slash_between_plain_names` (`"quality/bugs"` ok; `"a/b/c"`, `"../x"`, `"a/"` refused).
  - `tests/cli_box.rs` `a_verb_runs_with_the_address_as_its_key`: box `quality` with collection `bugs` and verb `echo.py` printing `codescout.box.key()`, `.box()`, `.collection()` → stdout `quality/bugs quality bugs`; the script lives at `.codescout/box/scripts/quality/bugs/echo.py`.
  - `tests/cli_box.rs` `a_verb_add_through_the_helper_reenters_with_the_address` (Review Focus 5): a verb calling `codescout.box.add(title="t", kind="bug")` files `docs/boxes/quality/bugs/<key>.md`.
  - `tests/cli_box.rs` `a_bare_name_two_boxes_hold_refuses_add_and_names_both` (Review Focus 2): stderr/stdout holds `quality/inbox` and `runtime/inbox`, exit 2, no file written.
  - `tests/cli_box.rs` `promote_to_an_address`: `codescout box quality/bugs promote <e> --to knowledge/laws` files in `docs/boxes/knowledge/laws/`.
- [ ] **Step 2: Run them, expect FAIL.**
- [ ] **Step 3: Implement**; every place that turned a key into a folder now goes through `resolve` or `Address::dir`. `new.rs` `check_destinations` walks one folder level more.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --test cli_box` and `cargo test --lib cli::boxes`; expect PASS.
- [ ] **Step 5: Commit** `feat(box): a collection is addressed box/collection; verbs and state nest under the box`.

---

### Task 6: The box view, the root view, and the core verbs on a box key

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_box`, `open_root`, `gather_root`, `root_json`, `root_text`, `box_line` L680), `mod.rs` (`show`, `run_a_verb`), `write.rs` (`add`), `read.rs` (`list`, `find`), `check.rs` (`check_box`), `end.rs` (`ended` L370: write `ended:`, no move; remove `stream_dir`, `archive_dir`, `move_dir` use), `src/cli/boxes/root.rs` (`ROOT_LEDGER` in `new.rs:41`)
- Test: `tests/cli_box.rs`, `src/cli/boxes/open.rs`, `src/cli/boxes/end.rs`

**Interfaces:**
- Consumes: `box_keys`, `parse_box_readme`, `collection_addresses`, `resolve` (Task 4).
- Produces:
  - `pub fn route_add(root: &Path, box_key: &Key, kind: Option<&str>) -> Result<Address, Refusal>` in `write.rs`: the one collection of the box that declares `kind`; with no kind, the box's only collection; otherwise a refusal whose text lists `codescout box <address> add` per candidate.
  - Resolution order of `codescout box <target>`: a box key wins; then `resolve`. A box key with a verb: core read verbs (`list`, `find`, `check`, `help`) run over every collection, each row naming its address; entry verbs (`show`, `now`, `edit`, `close`, `supersede`, `reaffirm`, `timeline`, `decisions`) find the entry key in any collection of the box; `add` goes through `route_add`; `end` on a box of several collections refuses and names them; an own verb runs when exactly one collection of the box has it, else refuses naming each address.
  - Open view of a collection: one added line `in box <box> (key <box>-<collection>)`; its JSON gains top-level `box`, `address`, `dir`.
  - Root view: a box of one collection prints today's line; a box of several prints `"{box} (box) {n} collections  {summary}"` then `"  {collection} ({lifetime}) {hot} hot"` per live collection. JSON `collections` items gain `box` and `address`; a new top-level `boxes: [{key, title, summary, collections: [address]}]`.
  - `ROOT_LEDGER` becomes the address `"runtime/runtime"`; `codescout box add` (root form) files there.
  - `end`: writes the line `ended: <today>` into the readme frontmatter by a byte-preserving splice (after `exit_when:`; never parse and re-emit the frontmatter: [[2026-11-26-bl-34-repairing-a-frontmatter-id-re-serializes-the-whole:BL-34]]), through the catalogued write the other box writes use; the answer prints the commit line for the readme only.

- [ ] **Step 1: Write failing tests**
  - `add_on_a_box_routes_by_kind`: box `runtime` with `runtime` (kinds `note`) and `residuals` (kinds `residual`, `measurement`); `codescout box runtime add --kind measurement --title t` files in `docs/boxes/runtime/residuals/`.
  - `add_on_a_box_refuses_a_kind_two_collections_declare` (both declare `residual`): exit 2, text holds `codescout box runtime/runtime add` and `codescout box runtime/residuals add`.
  - `a_box_key_wins_over_a_bare_collection_name` (Review Focus): box `bugs` and box `quality` holding `bugs` → `codescout box bugs` opens box `bugs`; `codescout box quality/bugs` opens the collection.
  - `the_root_view_groups_a_box_of_several_collections` (text lines exact as above) and `a_box_of_one_collection_prints_todays_line`.
  - `end_writes_ended_and_moves_nothing`: after `codescout box codescout/recon end`, `docs/boxes/codescout/recon/readme.md` holds `ended: <today>`, every other byte of the readme is unchanged, no folder moved; the root view no longer lists `recon`; `codescout box codescout/recon list --all` still lists its entries.
- [ ] **Step 2: Run them, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --test cli_box` and `--lib cli::boxes`; expect PASS.
- [ ] **Step 5: Commit** `feat(box): a box opens, lists, files and checks over its collections`.

---

### Task 7: `box new` makes a collection at an address

**Files:**
- Modify: `src/cli/boxes/new.rs` (`NEW_USAGE` L44, `NewArgs` L192, `parse_args` L206, `door_input` L270, `check_box_is_free` L663, `make` L783), `src/librarian/tools/create_lifecycle.rs` (`place_readme` L401, `READMES_AT` L311), `src/librarian/tools/create.rs` (`CREATE_COLLECTION_HINT` L351)
- Test: `tests/cli_box.rs`, `src/cli/boxes/new.rs`

**Interfaces:**
- Consumes: `target_name`, `Address`, `box_keys`, `parse_box_readme`.
- Produces:
  - `codescout box new <template> <box>/<collection> --title "<t>"` and `codescout box new <template> <name> --title "<t>"` (box and collection both `<name>`).
  - `door_input` returns `rel_path = docs/boxes/<box>/<collection>/readme.md` and puts `lifetime` in `extra`.
  - A missing box readme is written first (`kind: box`, `title` = the box key with its first letter upper-cased); the answer adds the line `made the box <box> (title "<Title>"); change its title in docs/boxes/<box>/readme.md`.
  - `check_box_is_free` refuses when `docs/boxes/<box>/<collection>/` holds files; a box name equal to a reserved key or a root verb is refused as today.
  - `READMES_AT` and `CREATE_COLLECTION_HINT` read `docs/boxes/<box>/<collection>/readme.md`.

- [ ] **Step 1: Write failing tests** `new_with_an_address_makes_the_box_too` (both readmes exist, the box line printed, the commit line names both paths), `new_with_a_bare_name_makes_a_box_of_one` (`docs/boxes/notes/notes/readme.md`), `new_into_an_existing_box_keeps_its_readme` (bytes unchanged).
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `--test cli_box new_` and `--lib cli::boxes::new`; expect PASS.
- [ ] **Step 5: Commit** `feat(box): box new makes a collection at box/collection, and the box when it is missing`.

---

### Task 8: The old layout is refused

**Files:**
- Create: `src/cli/boxes/migrate.rs` (this task: only `old_layout`)
- Modify: `src/cli/boxes/mod.rs` (`run` L908: refuse first, except `migrate` and `help`), `src/cli/hot_view.rs` (`run`), `src/librarian/lifecycle/collection.rs` (`CollectionLoadError::OldLayout`), `src/cli/boxes/root.rs` (`legacy_folder_problems` L197 gains the old layout line)
- Test: `tests/cli_box.rs`, `src/cli/boxes/migrate.rs`

**Interfaces:**
- Produces:
  - `pub fn old_layout(root: &Path) -> Vec<String>` (the old collection folders: `docs/trackers/{ledgers,streams,temp}/<key>/` holding a `readme.md`, sorted; flat files do not count).
  - `pub const OLD_LAYOUT: &str = "the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first";` printed as `NOT DONE — {OLD_LAYOUT}`, exit 2, by every `codescout box` command except `migrate` and `help`, by `codescout hot-view`, and by `doc(create)` in entry mode (`CollectionLoadError::OldLayout`).

- [ ] **Step 1: Write failing tests** `an_old_layout_refuses_every_box_command` (`codescout box`, `codescout box bugs list`, `codescout box add ...` → exit 2, the exact line, nothing written), `flat_files_under_docs_trackers_temp_do_not_trigger_the_refusal`, `help_runs_on_an_old_layout`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Commit** `feat(box): an old tracker layout is refused with the migrate command`.

---

### Task 9: The relayout planner and the citation rewriter (pure)

**Files:**
- Create: `src/librarian/lifecycle/relayout.rs`, `src/librarian/lifecycle/relayout/tests.rs`
- Test: those

**Interfaces:**
- Consumes: `Address`, `Lifetime`, `BOXES_DIR`.
- Produces:
  - `pub struct Mapping { pub boxes: BTreeMap<String, Vec<String>>, pub skip: Vec<String> }` (serde, `deny_unknown_fields`; `skip` defaults to `[".codescout/audit/", "docs/research/data/"]`); `pub fn parse_mapping(text: &str) -> Result<Mapping, Vec<String>>` (each collection in at most one box; plain names).
  - `pub struct OldCollection { pub key: String, pub lifetime: Lifetime, pub dir: String, pub files: Vec<String>, pub readme: Option<String> }` (`readme` is `None` for a folder that a late branch left without one).
  - `pub struct RelayoutInput<'a> { pub mapping: &'a Mapping, pub old: Vec<OldCollection>, pub text_files: &'a BTreeMap<String, String>, pub existing_boxes: BTreeSet<String>, pub today: NaiveDate }`
  - `pub struct RelayoutPlan { pub moves: Vec<(String, String)>, pub readmes: Vec<(String, String)>, pub box_readmes: Vec<(String, String)>, pub verb_dirs: Vec<(String, String)>, pub rewrites: Vec<Rewrite>, pub by_hand: Vec<(String, String)>, pub skipped: Vec<String> }` with `pub fn is_empty(&self) -> bool`; `pub struct Rewrite { pub path: String, pub text: String, pub count: usize }`.
  - `pub fn plan_relayout(input: &RelayoutInput) -> RelayoutPlan`: an unmapped collection becomes a box of one with its own key; each file moves from `docs/trackers/<l>/<k>/x` to `docs/boxes/<box>/<k>/x`; each readme gains the line `lifetime: <ledger|stream>` right after `title:` (a byte-preserving insert); a box readme is planned only for a box not in `existing_boxes` (title = key with first letter upper-cased, `summary` = the first collection's summary line); verb dirs `.codescout/box/scripts/<k>` → `.codescout/box/scripts/<box>/<k>` and the same for `state`.
  - `pub fn rewrite_citations(text: &str, paths: &[(String, String)], keys: &[(String, String)]) -> (String, usize)`: one pass; a path matches only at a boundary (the char before is not `[A-Za-z0-9_-]`, the char after is `/`, a space, a quote, `)`, `` ` ``, `]`, `:`, `#`, end, or punctuation that is not `-`/`_`/a letter/digit); a key is rewritten only inside `[[` `]]` (whole token, or before `#`/`:`/`|`). The `regex` crate has no look-around: match with `find_iter` and check the neighbours by hand.
  - Frontmatter is never rewritten: a hit there goes to `by_hand` with reason `in frontmatter`; so does a relative link (`../trackers/...`).

- [ ] **Step 1: Write failing tests**
  - `an_unmapped_collection_becomes_a_box_of_one`, `a_mapped_collection_moves_into_its_box`, `a_readme_gains_lifetime_after_title_byte_for_byte`.
  - `rewrite_citations_respects_folder_boundaries` (Review Focus 3): `docs/trackers/ledgers/bugs/x.md` → rewritten; `docs/trackers/ledgers/bugs-old/x.md` and `docs/trackers/ledgers/bugsy` → untouched; a path inside a fenced block → rewritten; `[[horizon]]` and `[[horizon#R-2]]` → `[[knowledge-horizon]]`, `[[knowledge-horizon#R-2]]`; `horizon` outside brackets → untouched.
  - `a_frontmatter_hit_is_left_for_a_hand`, `skipped_prefixes_are_listed_and_not_read`.
  - `a_late_entry_in_an_old_folder_without_readme_moves_to_the_kept_mapping` (input: `OldCollection{readme: None, files: [late entry]}`, `existing_boxes` holds `quality`) → one move, no readme, no box readme.
  - `a_second_plan_after_the_moves_is_empty`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Commit** `feat(lifecycle): plan the move of an old tracker layout to docs/boxes`.

---

### Task 10: `codescout box migrate`

**Files:**
- Modify: `src/cli/boxes/migrate.rs`, `src/cli/boxes/mod.rs` (`migrate` as a reserved key in `RESERVED_KEYS` `new.rs:28`, dispatch before the old-layout refusal), `src/cli/boxes/end.rs` (`move_dir` L350 becomes `pub(super)`)
- Test: `tests/cli_box.rs`

**Interfaces:**
- Consumes: `plan_relayout`, `parse_mapping`, `rewrite_citations` (Task 9); `old_layout` (Task 8); `open_fresh` (`src/librarian/derived/reader.rs:81`); `crate::cli::write_lock::take`.
- Produces: `codescout box migrate [--mapping <file>] [--apply] [--json]`.
  - The mapping: `--mapping`, else `.codescout/box/migrate.json`, else none. `--apply` with `--mapping` writes the mapping to `.codescout/box/migrate.json`.
  - Text files in scope: `git ls-files -z` minus `mapping.skip` prefixes minus files with a NUL in the first 8000 bytes.
  - Dry run output, one line each: `move <old> -> <new>` (per collection folder, with the file count), `readme <path>: lifetime <l>`, `box <path>`, `verbs <old> -> <new>`, `rewrite <path>: <n> citation(s)`, `by hand <path>: <reason>`, `skipped <prefix>: <n> file(s)`, then `summary: ...` or `nothing to migrate`. Exit 0.
  - `--apply`: takes the write lock, refuses when a path it would write holds uncommitted changes (names them), moves each collection folder with `git mv <old> <new>` (through `move_dir` with a `git mv` closure; a folder git does not track moves with `std::fs::rename`), moves verb and state folders the same way, writes readmes, box readmes and rewrites, calls `open_fresh` when the checkout is opted in to the derived index (`derived::guard::opted_in`), and prints the `git add`/`git commit` line. It never commits.

- [ ] **Step 1: Write failing tests**
  - `migrate_dry_run_writes_nothing_and_lists_every_move` (fixture: `docs/trackers/ledgers/bugs`, `docs/trackers/streams/recon`, a doc citing `docs/trackers/ledgers/bugs/x.md`).
  - `migrate_apply_moves_with_git_mv_and_keeps_entry_counts` (after apply: `git status --porcelain` shows renames `R`, entry counts per collection equal, `codescout box check` exit 0 on each box, the citing doc points at `docs/boxes/...`).
  - `migrate_with_a_mapping_groups_collections` and `the_mapping_is_kept_for_the_next_run`.
  - `a_late_branch_entry_is_folded_in_by_a_second_run` (Review Focus 4): after apply and commit, add `docs/trackers/ledgers/bugs/2026-12-01-late.md` plus a doc citing it; second `migrate --apply` moves it to the mapped collection and rewrites the citation; a third dry run prints `nothing to migrate`.
  - `migrate_refuses_over_uncommitted_changes_it_would_write`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --test cli_box migrate_`; expect PASS.
- [ ] **Step 5: Commit** `feat(box): codescout box migrate moves an old tracker layout to docs/boxes, and can run again`.

---

### Task 11: `codescout trackers` writes into `docs/boxes/`

**Files:**
- Modify: `src/librarian/tracker_migration/mapping.rs` (`Target` L76, `parse_mapping` L258-263), `src/librarian/tracker_migration/plan.rs` (L160-170, L697, L1079, L1097, L1104), `src/cli/trackers.rs` (`collection_dir` L1110-1119, `dirty_paths` L1339), `src/librarian/tracker_migration/check.rs` (L554)
- Modify (fixtures): `src/librarian/tracker_migration/plan/tests.rs`, `tests/` mapping fixtures (`grep -rln "lifecycle = " tests src`)
- Test: `plan/tests.rs`, `mapping.rs` tests

**Interfaces:**
- Produces: `pub struct Target { pub r#box: String, #[serde(default)] pub collection: Option<String>, pub lifetime: String, #[serde(default)] pub ended: bool, #[serde(default)] pub existing: bool }` (`deny_unknown_fields`; TOML key `box`). The target folder is `Address::dir()`; `lifetime` goes into the readme; `ended = true` writes `ended: <now>`. `plan_migration` and `trackers.rs::collection_dir` share one function `pub fn target_address(m: &Mapping, old_key: &str) -> Address` in `plan.rs`.

- [ ] **Step 1: Write failing tests** `a_mapping_targets_a_box_and_a_lifetime` (`[target] box = "quality"`, `lifetime = "ledger"` → `plan.target_dir == "docs/boxes/quality/<key>"`, readme has `lifetime: ledger`), `the_old_lifecycle_field_is_refused_with_the_new_fields_named`, `ended_writes_the_ended_line`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement**; update fixtures.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib tracker_migration` and `--test` files that run `codescout trackers`; expect PASS.
- [ ] **Step 5: Commit** `feat(trackers): a flat tracker migrates into docs/boxes/<box>/<collection>`.

---

### Task 12: The two verbs, the bundle convention, and the agent-facing text

**Files:**
- Modify: `.codescout/box/scripts/quality/frictions/note.py` (L40, L467), `.codescout/box/scripts/quality/albert-feedback/file.py` (L32, L231), their tests; `.codescout/harness.md` ("Making a box", "Add a verb": the nested folder and `Path(__file__).resolve().parent.parent.name` = collection, one `.parent` more = box); `src/cli/boxes/root.rs` (`render_candidates` ~L280: `**Grown from:** [[<box>-<collection>]]`); `src/prompts/guides/librarian.md`, `src/prompts/guides/librarian-runtime.md`, the `tracker-conventions` guide source, and every user-facing text that says "ledgers, streams or temp" (`collection.rs:93`, `create_lifecycle.rs:311,412`, `create.rs:351`, `mapping.rs:259`, `plan.rs:1081`); `CLAUDE.md` and `.codescout/system-prompt.md` paths; `src/prompts/README.md` rules for `ONBOARDING_VERSION`.
- Test: `tests/test_box_verbs_have_tests.py`, the verbs' own tests, `src/prompts/mod.rs` tests

**Interfaces:**
- Consumes: `codescout.box.key()`, `.box()`, `.collection()` (Task 5).

- [ ] **Step 1: Write failing tests** `test_note_files_in_the_box_it_runs_in` (in `.codescout/box/scripts/quality/frictions/tests/test_note.py`: with `CODESCOUT_BOX_KEY=other/frictions` the `doc.create` call gets `collection="other/frictions"`), the same for `albert-feedback/file.py`; a Rust test `no_agent_text_names_the_lifecycle_folders` that greps `src/prompts/**` and `.codescout/harness.md` for `docs/trackers/ledgers`, `docs/trackers/streams`, `ledgers, streams or temp` and expects none.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement**; bump `ONBOARDING_VERSION` only if `src/prompts/README.md` says the changed slice requires it.
- [ ] **Step 4: Run** `python3 scripts/python-tests.py` and `scripts/with-slot.sh cargo test --lib prompts`; expect PASS.
- [ ] **Step 5: Commit** `docs(box): agent text and the two key-bound verbs follow the box/collection address`.

---

### Task 13: Migrate this repository

**Files:**
- Create: `.codescout/box/migrate.json`
- Modify: everything `migrate --apply` writes; `.codescout/key-space.toml` if a path in it moved; remove the `#[ignore]` of Task 3.

**Interfaces:**
- Consumes: the binary built from this branch (`target/.../codescout`, not the installed one).

- [ ] **Step 1: Write the mapping**

```json
{"boxes": {"runtime": ["runtime", "residuals", "recon", "work-streams", "context-migration"],
           "quality": ["bugs", "frictions", "albert-feedback"],
           "knowledge": ["adr", "laws", "debug", "horizon"]},
 "skip": [".codescout/audit/", "docs/research/data/", "src/", "tests/"]}
```

- [ ] **Step 2: Dry run** `<built codescout> box migrate --mapping .codescout/box/migrate.json`; expect 12 collection moves (430 files), 3 box readmes, no `by hand` line outside frontmatter hits; read every `by hand` line and fix those by hand.
- [ ] **Step 3: Apply**, then `<built codescout> box check` for `runtime`, `quality`, `knowledge`: exit 0; entry counts equal the counts before (record them in Step 2).
- [ ] **Step 4: Fix by hand** the remaining `docs/trackers/(ledgers|streams|temp)` mentions in `src/` and `tests/` that are real citations (doc comments), not fixtures: `git grep -nE "docs/trackers/(ledgers|streams|temp)" -- src tests` must list only fixture strings.
- [ ] **Step 5: Remove the `#[ignore]`s of Task 3; run** `./scripts/gate.sh` (start it with `run_in_background=true` and end the turn; the companion hook wakes the session). Expect all lanes green.
- [ ] **Step 6: Commit** `chore(trackers): move the boxes of this repository to docs/boxes (runtime, quality, knowledge)`, after `post_notice` to the sessions of this repository: the paths moved, run `codescout box migrate --apply` again after merging a branch that added an entry under `docs/trackers/`.

---

### Task 14: Integration

- [ ] **Step 1:** Rebase the branch onto `experiments`; run `migrate` once more (it folds entries added on `experiments` since Task 13) and commit if it changed anything.
- [ ] **Step 2:** `./scripts/gate.sh` in the main checkout lease (background, wake hook). Expect green.
- [ ] **Step 3:** Merge per `docs/RELEASE.md`; release B per `docs/RELEASE.md` only after release A and the claude-plugins hook plan (`claude-plugins/docs/superpowers/plans/2026-11-24-hooks-ask-codescout-for-box-dirs.md`) are shipped.
- [ ] **Step 4:** After release B: `codescout box migrate` then `--apply` in `claude-plugins` and `mirela/backend-kotlin` (operator present).
- [ ] **Step 5:** Close [[2026-11-24-box-verbs-hard-code-their-own-box-key-so-a-verb-cannot-run]] with `codescout box quality/bugs provenance <entry> <sha>`; mark the horizon entry [[2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes]] `adopted` with `**Promoted to:**` this spec.
