# Box list ranks what to work on — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box <bugs> list` and the hot view rank entries by readme-declared importance (severity first, `zombie` last), show the rank values and a status hint on each row, and `edit` can move an entry to a non-terminal status such as `landed` or `zombie`.

**Architecture:** Three optional readme keys (`rank`, `sink`, `hints`) parse into one `Ranking` value on `CollectionSchema`. One pure function in a new file `src/librarian/lifecycle/ranking.rs` turns an entry into a sortable `RankKey`; the hot view and `list` both sort with it. `edit`'s set form gains `status`, validated against the readme and written through the same `rewrite` path `close` uses, so the status log stays consistent.

**Tech Stack:** Rust (codescout, branch `experiments`), serde_yaml frontmatter, the box Python API (`src/cli/py/codescout.py`), pytest for box scripts.

**Spec:** `docs/superpowers/specs/2026-11-26-box-list-ranks-what-to-work-design.md` (commit `458c15efc`). Recon entries: `[[2026-11-25-box-list-ranks-design-no-core-verb-moves-an-entry-between]]`, `[[2026-11-25-box-list-ranks-design-list-sorts-by-created-the-hot-view-by]]`.

## Global Constraints

- A readme without `rank`, `sink` and `hints` ranks exactly as today: the hot view by `status_since` descending (revisit-due first, flagged next), `list` by `created` descending then key. Every existing hot-view and list test stays green unchanged.
- `listing::rows` keeps its order; `find` and `resolve` do not change.
- `rank` names enum fields only; the first value in the enum's `values` ranks first; a missing value ranks after every present one.
- `sink` and `hints` name declared statuses only. Errors go through `malformed(key, detail)` like `parse_kind_list`.
- Order: revisit-due → non-sink (rank fields, then flagged, then `status_since` desc, then key) → sink (same sub-order). Severity ranks above the stale flag.
- `list` computes no stale and no suspect flag.
- `edit` refuses a terminal status with `NOT DONE — <s> is terminal; use close <entry> <s>`; refuses an undeclared status listing the declared non-terminal ones; refuses an entry already terminal, naming its status.
- Agent-facing text states the current situation only (no "was", "formerly").
- Commit with explicit pathspecs only (`git add -- <paths>`; `git commit -m … -- <paths>`); other sessions share this checkout.
- Tests: `scripts/with-slot.sh cargo test --lib <filter>`; the gate before the last commit: `./scripts/gate.sh` (run in the background; the hook wakes the session).

## Review Focus

1. **An enum value the readme does not declare** (a hand-edited `severity: High` or `critical`): the entry ranks as missing, never panics. → Task 2 test `an_undeclared_rank_value_ranks_as_missing`.
2. **`edit` to a blocked-class status without `revisit_by`**: refused with the `revisit_by` reason, nothing written. → Task 5 test `edit_status_to_a_blocked_status_without_revisit_by_is_refused`.
3. **`edit` to the status the entry already has** (re-observing a `zombie`): accepted, the log gets `<status> confirmed`, `status_since` moves to today, `check` stays clean. → Task 5 test `edit_status_to_the_same_status_confirms_it`.
4. **Status and fields in one `edit`** where the field is invalid: the whole write is refused and the status is unchanged. → Task 5 test `edit_status_with_an_invalid_field_writes_nothing`.
5. **Only the second rank field is set** (`rank: [severity, area]`, no entry has `severity`): the second field decides. → Task 2 test `the_second_rank_field_decides_when_the_first_is_missing_everywhere`.

---

### Task 1: Parse `rank`, `sink`, `hints` into `CollectionSchema::ranking`

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (constants beside `KEY_HOT_CAP` at :285; struct `CollectionSchema` :124; `parse_schema` :631; tests module)
- Modify (compile only): every `CollectionSchema { … }` literal — `src/cli/boxes/commit.rs:1105`, `src/librarian/lifecycle/write/tests.rs:62,66,1940`, `src/librarian/lifecycle/entry.rs:396,717`, `src/librarian/tracker_migration/plan/tests.rs:778` — add `ranking: Ranking::default()`.

**Interfaces:**
- Produces:
  ```rust
  pub const KEY_RANK: &str = "rank";
  pub const KEY_SINK: &str = "sink";
  pub const KEY_HINTS: &str = "hints";
  #[derive(Clone, Debug, Default, PartialEq)]
  pub struct Ranking {
      pub rank: Vec<String>,               // enum field names, in order
      pub sink: Vec<String>,               // declared statuses
      pub hints: BTreeMap<String, String>, // declared status -> one short phrase
  }
  impl Ranking { pub fn is_empty(&self) -> bool } // true when rank and sink are both empty
  // new field on CollectionSchema:
  pub ranking: Ranking,
  ```

- [ ] **Step 1: Write the failing tests** in `schema.rs` tests (use the existing `LEDGER` constant pattern: a readme string with `fields: severity: {type: enum, values: [high, medium, low]}`):
  - `rank_sink_and_hints_parse`: `rank: [severity]`, `sink: [parked]`, `hints: {open: look}` → `ranking.rank == ["severity"]`, `ranking.sink == ["parked"]`, `ranking.hints["open"] == "look"`.
  - `no_ranking_keys_give_an_empty_ranking`: the plain `LEDGER` → `ranking == Ranking::default()` and `is_empty()`.
  - `rank_on_a_non_enum_field_is_malformed`: `rank: [covers]` (a list field) → `Err` whose text contains `` `rank` `` and `covers`.
  - `rank_on_an_undeclared_field_is_malformed`: `rank: [nope]` → `Err` containing `nope`.
  - `sink_or_hint_on_an_undeclared_status_is_malformed`: `sink: [bogus]` → `Err` containing `` `sink` `` and `bogus`; `hints: {bogus: x}` → `Err` containing `` `hints` ``.
  - `an_empty_hint_is_malformed`: `hints: {open: ""}` → `Err`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib lifecycle::schema` — expected: the new tests fail to compile (`Ranking` unknown).
- [ ] **Step 3: Implement** `parse_ranking(fm, fields: &BTreeMap<String, FieldType>, declared_statuses: Option<&[String]>, errs) -> Ranking` in `schema.rs`, modelled on `parse_kind_list` (:542). `hints` is a YAML map of string to non-empty one-line string. Call it in `parse_schema` after `parse_fields` and `parse_statuses`; add `ranking` to the struct and the `Ok(CollectionSchema { … })` literal; fix the literals listed above.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib lifecycle::schema` and `scripts/with-slot.sh cargo test --lib --no-run` — expected: PASS, and the whole lib compiles.
- [ ] **Step 5: Commit** `feat(box): readme keys rank, sink and hints parse into CollectionSchema::ranking` with the paths above.

### Task 2: `RankKey` — one sortable key per entry

**Files:**
- Create: `src/librarian/lifecycle/ranking.rs` (register `pub mod ranking;` in `src/librarian/lifecycle/mod.rs`)

**Interfaces:**
- Consumes: `Ranking`, `FieldType` (Task 1).
- Produces:
  ```rust
  /// Sorts ascending: non-sink before sink, then each rank field by declared value order,
  /// a missing or undeclared value after every declared one.
  #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
  pub struct RankKey { pub sink: bool, pub ranks: Vec<usize> }
  pub fn rank_key(ranking: &Ranking, fields: &BTreeMap<String, FieldType>,
                  status: &str, values: &BTreeMap<String, serde_json::Value>) -> RankKey;
  /// The declared values of the rank fields an entry has, in `rank` order (for display).
  pub fn rank_values(ranking: &Ranking, values: &BTreeMap<String, serde_json::Value>) -> Vec<String>;
  pub fn hint<'a>(ranking: &'a Ranking, status: &str) -> Option<&'a str>;
  ```
  A missing value's index is `values.len()` of that enum. An empty `Ranking` gives `RankKey { sink: false, ranks: vec![] }` for every entry.

- [ ] **Step 1: Write the failing tests** in `ranking.rs` (`#[cfg(test)]`, ranking `{rank: [severity], sink: [zombie]}`, severity `Enum([high, medium, low])`):
  - `high_ranks_before_low_and_missing_ranks_last`: keys for `high`, `low`, none → `high < low < none`.
  - `a_sink_status_ranks_after_every_other_status`: `rank_key(.., "zombie", {severity: high}) > rank_key(.., "open", {})`.
  - `an_undeclared_rank_value_ranks_as_missing`: `{severity: "High"}` equals the key of `{}`.
  - `the_second_rank_field_decides_when_the_first_is_missing_everywhere`: `rank: [severity, area]`, `area` `Enum([core, edge])`; `{area: core} < {area: edge}`.
  - `an_empty_ranking_gives_equal_keys`: `Ranking::default()` → same key for `zombie/high` and `open/{}`.
  - `rank_values_and_hint`: `rank_values(.., {severity: high}) == ["high"]`; `hint(.., "landed") == Some("verify")` with `hints: {landed: verify}`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib lifecycle::ranking` — expected: FAIL (module empty).
- [ ] **Step 3: Implement** the three functions.
- [ ] **Step 4: Run** the same command — expected: PASS.
- [ ] **Step 5: Commit** `feat(box): RankKey ranks an entry by the readme's rank and sink`.

### Task 3: The hot view sorts by `RankKey` and shows rank values and the hint

**Files:**
- Modify: `src/librarian/lifecycle/hot_view.rs` (`HotEntry` :45, `fn hot_view` :120 sort at the `hot.sort_by`, `fn render_markdown` :231, tests)

**Interfaces:**
- Consumes: `rank_key`, `rank_values`, `hint` (Task 2); `loaded.node().schema.ranking` and `.fields`.
- Produces: `HotEntry` gains `pub rank: Vec<String>` and `pub hint: Option<String>` (serialised; `#[serde(skip_serializing_if = …)]` for empty/None so today's JSON is unchanged).

Sort key, ascending: `(group == 0 ? 0 : 1, rank_key, flagged ? 0 : 1, Reverse(status_since), key)` where `flagged` is today's group 1 (stale or suspect). With an empty `Ranking` this equals today's `(group, status_since desc, key)`.

Line: after the existing reason text (and before the suspect part), append ` · <values joined by " ">` when `rank` is non-empty, then ` — <hint>` when `hint` is some. Example: `- [[k]] t: open since 2026-11-25 · high — verify`.

- [ ] **Step 1: Write the failing tests** (new helper `ranked_readme(extra)`: statuses `{open: open, landed: open, zombie: open, waiting: blocked, fixed: terminal}`, `fields: {severity: {type: enum, values: [high, medium, low]}}`, `rank: [severity]`, `sink: [zombie]`, `hints: {landed: verify}`; entries get `severity: …` via `entry(.., extra)`):
  - `a_cap_keeps_high_entries_over_newer_unrated_ones`: `hot_cap: 2`; `high` dated 2026-10-01, `medium` 2026-10-02, two unrated 2026-11-10 → keys `[high, medium]`, `hidden == 2`.
  - `a_high_zombie_ranks_below_a_low_open`: keys order `[low-open, high-zombie]`.
  - `severity_ranks_above_the_stale_flag`: `stale_after: 30d`; a stale `low` and a fresh `high` → `high` first.
  - `a_revisit_due_entry_stays_first`: a due `waiting` entry with no severity before a `high open`.
  - `a_landed_entry_is_hot_and_its_line_ends_with_the_hint`: render contains `· high — verify`.
  - `a_view_without_ranking_renders_and_serialises_as_before`: the existing `render_markdown_follows_the_contract` expected string stays byte-equal (no change needed; run it).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib lifecycle::hot_view` — expected: the new tests FAIL.
- [ ] **Step 3: Implement** the sort key and the two `HotEntry` fields (fill them where each `HotEntry` is built, including `suspect_entry`), and the line suffix.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib lifecycle::hot_view` and `scripts/with-slot.sh cargo test --lib hot_view` — expected: PASS, all old tests unchanged.
- [ ] **Step 5: Commit** `feat(box): the hot view ranks by severity and sinks zombie, with rank values and hints on the line`.

### Task 4: `list` sorts by `RankKey` and shows rank values and the hint

**Files:**
- Modify: `src/cli/boxes/read.rs` (`pub fn list` :363; the text row at the `"{}  {}  {}\n"` format; the JSON entry object; tests near `list_shows_live_entries_newest_first_and_counts_the_rest` :1645)

**Interfaces:**
- Consumes: Task 2; `node.schema.ranking`, `node.schema.fields`; `row.node.meta.fields`, `row.node.meta.status`, `row.live`.

When `ranking.is_empty()`, `shown` keeps today's order. Otherwise sort `shown` stably by `(row.live ? 0 : 1, rank_key)`; inside equal keys the `created`-desc order from `rows()` stays (stable sort). Text row: `<key>  <status>  <values joined by " ">  <title>[ — <hint>]`; the values column is left out when the entry has none. JSON entry: add `"rank": [..]` and `"hint": "…"` only when present.

- [ ] **Step 1: Write the failing tests** (a box fixture whose readme has the Task 3 ranking; reuse the `list_of` helper :1633):
  - `list_with_rank_puts_high_first_and_zombie_last`: entries `low open` (newest), `high open` (oldest), `high zombie` → stdout lines in order `high open`, `low open`, `high zombie`, each row carrying its severity.
  - `list_shows_the_hint_after_the_title`: a `landed` entry's row ends with ` — verify`.
  - `list_all_puts_terminal_entries_after_live_ones_with_rank`: `--all` with a `high fixed` entry → it is after every live row.
  - `list_json_carries_rank_and_hint`: `entries[i]["rank"] == ["high"]`, `["hint"] == "verify"`; an unrated entry has no `rank` key.
  - `list_without_rank_is_unchanged`: the existing `list_shows_live_entries_newest_first_and_counts_the_rest` and `list_json_is_one_object_with_the_shape` (:1866) pass unchanged.
  - `find_order_is_unchanged_on_a_ranked_box`: `codescout box <k> find <word>` on the ranked fixture returns the `created`-desc order.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --bins boxes::read` — expected: the new tests FAIL. (If these tests live in the lib target, use `--lib`; the existing `list_of` tests decide which.)
- [ ] **Step 3: Implement** the re-sort and the row/JSON changes in `list` only.
- [ ] **Step 4: Run** the same command — expected: PASS.
- [ ] **Step 5: Commit** `feat(box): list ranks by the readme's rank and sink and shows rank values and hints`.

### Task 5: `edit` moves an entry to a non-terminal status

**Files:**
- Modify: `src/cli/boxes/write/rewrite.rs` (`Change::Set` :88 gains `status: Option<String>`; `change_of` Edit branch near :286-303 reads `status`; the `--status` flag for `edit` in `rewrite_flags` :137; dispatch :578)
- Modify: `src/memory/intent/boxes.rs` (`box_set` :1194 gains `status: Option<&str>`; tests near `box_close_with_a_non_terminal_status_is_refused` :3255)
- Modify: `src/cli/boxes/core.rs` (help text of `edit`)
- Modify: `src/cli/py/codescout.py` (`edit` :638)
- Test: `src/memory/intent/boxes.rs` tests; `src/cli/boxes/write/rewrite.rs` tests (parse); a py test beside the existing ones for `codescout.py` (find with `grep -rn "def test_.*edit" src/cli/py`).

**Interfaces:**
- Produces:
  ```rust
  Change::Set { title: Option<String>, fields: Map<String, Value>, status: Option<String> }
  pub(crate) async fn box_set(door: &dyn DocDoor, box_key: &str, subject: &str,
      title: Option<&str>, fields: &Map<String, Value>, status: Option<&str>) -> Result<Value>;
  ```
  Python: `def edit(self, entry, old=None, new=None, *, title=None, fields=None, status=None)` — old/new form, or the set form with any of `title`, `fields`, `status` (mixing the two forms raises `CodescoutError` before any call).
- `box_set` validates `status` against `bx.statuses` before any write, then passes it as `Some(status)` to `rewrite` (:1681), the path `box_close_with` uses, so `doc(update)` writes the `<from> -> <to>` or `<status> confirmed` log item. Answer gains `"status": <s>`.
- `{"status": …}` counts as a set (`sets` in `change_of`), so it cannot mix with `old`/`new`.

- [ ] **Step 1: Write the failing tests** in `boxes.rs` tests (fixture `notes` box: statuses include `open`, `parked` (blocked), `done`/`dropped` terminal; add `zombie: open` to that fixture's readme if absent, or use a second fixture):
  - `box_set_moves_an_open_entry_to_another_open_status_and_logs_it`: `box_set(.., status: Some("zombie"))` → frontmatter `status: zombie`; `log` ends with an item whose `status_after()` is `zombie`; `log_disagreement` is `None`.
  - `edit_status_to_a_terminal_status_is_refused_naming_close`: `Some("done")` → error contains `is terminal; use close`; file unchanged.
  - `edit_status_to_an_undeclared_status_lists_the_non_terminal_ones`: `Some("bogus")` → error contains `bogus` and `open`, not `done`.
  - `edit_status_of_a_terminal_entry_is_refused`: after `box_close_with(.., "done", None)`, `box_set(.., Some("open"))` → error names `done`.
  - `edit_status_to_a_blocked_status_without_revisit_by_is_refused`: `Some("parked")` → error mentions `revisit_by`; file unchanged.
  - `edit_status_to_the_same_status_confirms_it`: open → `Some("open")` → ok, last log item is `open confirmed`.
  - `edit_status_with_an_invalid_field_writes_nothing`: `Some("zombie")` + `{"nope": 1}` → error; status still `open`.
  - `edit_status_and_a_field_in_one_write`: `Some("zombie")` + `{"last_observed": "2026-11-11"}` (declare it scalar in the fixture) → both written, one log item.
  - In `rewrite.rs`: `edit_parses_status_as_a_set` (`{"status":"zombie"}` → `Change::Set { status: Some("zombie"), .. }`); `edit_status_with_old_is_refused` (`{"status":"zombie","old":"a","new":"b"}` → refusal text names one kind of change per call).
  - Python: `edit(entry, status="zombie")` sends `{"status":"zombie"}` to `edit`; `edit(entry, "a", "b", status="x")` raises before running a process.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib memory::intent::boxes` and the rewrite tests' target — expected: FAIL.
- [ ] **Step 3: Implement** the parse, the flag, `box_set`'s status check and pass-through, the dispatch, the help text (one clause: "or `{\"status\": …}` to move it to a status that is not terminal; a terminal one is `close`"), and the Python method.
- [ ] **Step 4: Run** the same commands plus the py test — expected: PASS; also `scripts/with-slot.sh cargo test --lib close` stays green.
- [ ] **Step 5: Commit** `feat(box): edit moves an entry to a non-terminal status and logs the move`.

### Task 6: The `issues` template and `provenance` know `landed`

**Files:**
- Modify: `src/cli/boxes/templates/issues/readme.md` (frontmatter and the Statuses text)
- Modify: `.codescout/box/scripts/quality/bugs/provenance.py`; Test: `.codescout/box/scripts/quality/bugs/tests/test_provenance.py`
- Test: whatever test loads the `issues` template (find with `grep -rn "templates/issues" src --include=*.rs`).

**Interfaces:**
- Consumes: Task 1 keys; Task 5 `codescout.box.edit(entry, status="landed")`.

Template frontmatter: `version: 2`; `statuses` gains `landed: open`; `fields.severity.values: [high, medium, low]`; add `rank: [severity]`, `sink: [zombie]`, `hints: {landed: verify, zombie: reproduce first}`. Statuses text gains: "`landed`: a fix is committed (see `## Fix provenance`); verify it, then `close … fixed`. `zombie`: not reproduced; set `last_observed` with `edit <entry> {\"status\": \"zombie\", \"fields\": {\"last_observed\": \"YYYY-MM-DD\"}}`."

- [ ] **Step 1: Write the failing tests**:
  - Rust: `the_issues_template_ranks_by_severity_and_sinks_zombie` — parse the template's frontmatter → `ranking.rank == ["severity"]`, `sink == ["zombie"]`, `hints["landed"] == "verify"`, `statuses["landed"] == Open`.
  - py: `test_provenance_sets_landed_on_an_open_entry` (entry status becomes `landed`, output line says so); `test_provenance_leaves_a_terminal_entry_status` (a `fixed` entry keeps `fixed`).
- [ ] **Step 2: Run** the Rust test and `pytest .codescout/box/scripts/quality/bugs/tests/test_provenance.py -q` — expected: FAIL.
- [ ] **Step 3: Implement** the template edit; in `provenance.py`, after the section write, call `codescout.box.edit(key, status="landed")` when the entry's class is `open` and its status is not already `landed`, and add `; status landed` to the one output line.
- [ ] **Step 4: Run** the same commands — expected: PASS.
- [ ] **Step 5: Commit** `feat(box): the issues template has landed, rank, sink and hints; provenance sets landed`.

### Task 7: Live readmes, the data correction, and the agent pattern (operator-gated)

**Files:**
- Modify: `docs/boxes/quality/bugs/readme.md` (codescout) — same keys as the template, `severity` reordered, Statuses text as in Task 6.
- Modify: `/home/marius/work/claude/claude-plugins/docs/boxes/bugs/bugs/readme.md` — same; committed in claude-plugins with its own pathspec commit.
- Modify: up to 24 entry files under `docs/boxes/quality/bugs/` (through `codescout box quality/bugs edit`, never by hand).
- Create: one entry in `knowledge/laws` (through `codescout box knowledge/laws add --kind law`).

- [ ] **Step 1: Readmes.** Edit both readmes; run `codescout box quality/bugs` and `codescout box --project /home/marius/work/claude/claude-plugins bugs` — expected: each loads with no schema error and the hot view ranks `high` first. Commit each repo's readme alone.
- [ ] **Step 2: Candidate list.** Print the 21 entries whose body matches `not reproduced|could not reproduce|no longer reproduces` and the 3 with `fixed in <sha>` (the scan of the spec's "Measured state"), one line each: key, current status, the matching sentence. Save it to the session scratchpad. **Stop and show it to the operator.** Only the entries the operator approves move.
- [ ] **Step 3: Apply.** For each approved "not reproduced" entry: `codescout box quality/bugs edit <key> '{"status":"zombie","fields":{"last_observed":"<date the prose names>"}}'`. For each approved "fixed in" entry: `codescout box quality/bugs provenance <key> <sha>` (sets `landed`). Then `codescout box quality/bugs check` — expected: no new finding. Commit the touched entry files by exact names.
- [ ] **Step 4: Agent pattern.** `codescout box knowledge/laws add --kind law --title "A box row shows what an agent needs to choose; the fact lives in a field, not in prose" --text body -` with: the measured case (session `8fe4d13e`, 4 of 7 subagents without a change, ~830 K tokens), the rule (`zombie` + `last_observed` for not reproduced; `landed` for a committed fix; set them with `edit`), and the check ("you know a bug from memory or a summary: run `box … show <key>` first").
- [ ] **Step 5: Gate.** `./scripts/gate.sh` in the background — expected: green. Report the result with its output.
