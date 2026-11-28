# Rank by Time and by a Statistic (self-contained box, part 3a) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A readme `rank:` can name the entry's time fields and declared `number` and `date` fields, with a `-` prefix for newest or largest first, so `list` and the hot view order by time or by a statistic.

**Architecture:** Two new field types (`Number`, `Date`) in `src/librarian/lifecycle/schema.rs` and `entry.rs` (`fits`). `Ranking.rank` becomes a list of `RankTerm { name, descending }`, parsed and checked in `parse_ranking`. One comparator, `rank_key` in `src/librarian/lifecycle/ranking.rs`, orders by every term kind; `list` (`src/cli/boxes/read.rs`) and the hot view (`src/librarian/lifecycle/hot_view.rs`) already call it and only pass the entry's four time fields in addition.

**Tech Stack:** Rust; `chrono::NaiveDate`; `serde_json` values; no new dependency.

**Spec:** `docs/superpowers/specs/2026-11-28-rank-by-time-and-statistic-design.md` (commit `1fd457154`). Horizon entry `2026-11-28-number-and-date-field-types-arrive-with-the-first-sort-or`.

## Global Constraints

- `rank:` is a list of names, each with an optional `-` prefix; ascending without it (for an enum field, ascending is the declared order, as today), newest or largest first with it.
- A name is valid when it is a declared `enum`, `number` or `date` field, or one of `created`, `status_since`, `revisit_by`, `closed`. Any other name, a `scalar`, `list` or `ref` field, and a name listed twice are refused by `parse_ranking`, one message each, naming the key `rank`.
- `number` accepts a JSON number only. `date` accepts a string that is a real calendar date as `YYYY-MM-DD`; `2026-02-30`, `2026-11-28T10:00:00Z` and `"last week"` do not fit; `null` is skipped as today. Both types are opt-in. `Display` prints `number` and `date (YYYY-MM-DD)`; the unknown-type message lists them.
- A missing value sorts last, whatever the direction. A value of the wrong shape counts as missing. No panic on any input.
- A box with no `rank:`, or with enum fields only, keeps exactly its present order. The tie-breaks stay behind the terms: `list` newest `created` first; the hot view revisit-due group first, then flagged before plain open, then `status_since` newest first, then key.
- `CARD` in `src/cli/boxes/core.rs` stays within its cap of 1150 bytes. Agent-facing text states the current situation only, with no history.
- Not in this plan: a `list --sort` flag, sorting `find`, filter operators on fields, converting a numeric string to a number.

## Review Focus

1. A box whose `rank:` lists enum fields only orders exactly as before; `-severity` reverses the declared order and a missing value still sorts last (Task 3).
2. A `number` term with a negative, zero and float value, and an entry with no value: ascending, descending, missing last (Task 3).
3. A hand-edited entry whose `date` or `number` value has the wrong shape: ranked as missing, no panic; `check` reports the field-type problem as it does today (Tasks 1, 3).
4. `revisit_by` and `closed` on entries that have none (live entries have no `closed`): missing last in both directions; in the hot view the revisit-due group still comes first (Task 3).
5. A `rank:` that names `-`, `--created`, a field that is `scalar`, an undeclared name, or the same name twice: the readme is refused with a message that names `rank` and the name (Task 2).

---

### Task 1: the `number` and `date` field types

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`FieldType`, `Display`, `parse_fields`, unknown-type messages), `src/librarian/lifecycle/entry.rs` (`fits`), and every other exhaustive `match` on `FieldType` the compiler reports (`cargo check --lib`; for `src/librarian/tracker_migration/plan.rs` `fields_of`, add a `Number` and a `Date` arm that pushes a problem as the `Ref` arm does, because a migration cell is text, and test it)
- Test: the `tests` modules of those files

**Interfaces:**
- Produces: `FieldType::Number`, `FieldType::Date` (unit variants).

- [ ] **Step 1: Write failing tests.** `schema.rs`: `number_and_date_fields_parse_and_display` (`type: number`, `type: date`; `Display` prints `number` and `date (YYYY-MM-DD)`; the unknown-type message names `number` and `date`). `entry.rs`: `a_number_fits_only_a_json_number` (`12`, `-3`, `0`, `0.5` fit; `"12"`, `true`, `[1]` do not; `null` skipped) and `a_date_fits_only_a_real_calendar_date` (`"2026-11-28"` fits; `"2026-02-30"`, `"2026-11-28T10:00:00Z"`, `"28.11.2026"`, `"last week"`, `20261128`, `""` do not). `plan.rs`: a column mapped to a `number` field and one to a `date` field each give the problem.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema lifecycle::entry tracker_migration` → FAIL.
- [ ] **Step 3: Implement** the variants, `Display`, the `parse_fields` arms and the `fits` arms (parse the date with `NaiveDate::parse_from_str(s, "%Y-%m-%d")` and require the round trip to equal `s`, so `2026-1-5` is refused).
- [ ] **Step 4: Run** the same command → PASS.
- [ ] **Step 5: Commit** `feat(schema): the number and date field types`, by pathspec, with the trailer.

### Task 2: rank terms in the readme

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`Ranking`, `parse_ranking`, the comment of `KEY_RANK`), and the tests that read `schema.ranking.rank` (`schema.rs` near `a_full_ledger_schema_parses`, `src/cli/boxes/templates.rs` near `the_issues_schema…`) so they compare names
- Test: the `tests` module of `schema.rs`

**Interfaces:**
- Consumes: `FieldType::Number`, `FieldType::Date` (Task 1).
- Produces: `pub struct RankTerm { pub name: String, pub descending: bool }` (derive `Clone, Debug, PartialEq, Eq`); `Ranking.rank: Vec<RankTerm>`; `pub const RANK_TIME_FIELDS: [&str; 4] = ["created", "status_since", "revisit_by", "closed"];`.

- [ ] **Step 1: Write failing tests.** `rank_accepts_enum_number_date_and_time_fields_with_an_optional_minus` (terms and `descending` as written, order kept); `rank_refuses_a_scalar_list_or_ref_field_an_undeclared_name_a_repeat_and_a_bare_minus` (each case: one `SchemaError` that names `rank` and the name; `-`, `--created`, `severity` and `-severity` together count as a repeat of one name); existing rank tests keep passing with names compared.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema boxes::templates` → FAIL.
- [ ] **Step 3: Implement** `RankTerm`, the parse (strip one leading `-`; the rest must be a valid name), and update the two existing assertions.
- [ ] **Step 4: Run** the same command → PASS.
- [ ] **Step 5: Commit** `feat(schema): rank takes number, date and time fields, with a minus for descending`.

### Task 3: one comparator for `list` and the hot view

**Files:**
- Modify: `src/librarian/lifecycle/ranking.rs` (`RankKey`, `rank_key`, `rank_values`), `src/cli/boxes/read.rs` (the `list` call sites at the `rank_key` and `rank_values` uses), `src/librarian/lifecycle/hot_view.rs` (`hot_view`, `suspect_entry`), `src/cli/boxes/core.rs` (the `list` help text), `.codescout/harness.md` (the `rank` line)
- Test: the `tests` modules of `ranking.rs`, `hot_view.rs`, `read.rs`; `tests/cli_box.rs` (real binary)

**Interfaces:**
- Consumes: `RankTerm`, `Ranking.rank: Vec<RankTerm>`, `RANK_TIME_FIELDS` (Task 2); `FieldType` (Task 1).
- Produces: `pub struct EntryTimes { pub created: NaiveDate, pub status_since: NaiveDate, pub closed: Option<NaiveDate>, pub revisit_by: Option<NaiveDate> }` (with a constructor from `EntryRow` and one from the entry meta that `list` holds); `rank_key(ranking: &Ranking, fields: &BTreeMap<String, FieldType>, status: &str, times: &EntryTimes, values: &BTreeMap<String, Value>) -> RankKey`; `rank_values` prints each term's value as a string (enum: the declared value, as today; number and date: the value; a missing, undeclared or wrong-shaped value is dropped).

- [ ] **Step 1: Write failing tests.** `ranking.rs`: `enum_terms_keep_their_order_and_a_minus_reverses_it_with_missing_last`; `a_date_term_orders_ascending_descending_and_missing_last`; `a_number_term_orders_negative_zero_and_float_values`; `each_time_field_is_a_term` (`created`, `status_since`, `revisit_by`, `closed`; an absent `revisit_by` or `closed` is missing); `a_wrong_shaped_value_ranks_as_missing_and_never_panics` (a number as a date field, a string as a number field, a list); `two_terms_break_a_tie_in_listed_order`; `an_empty_ranking_gives_equal_keys` keeps passing; `rank_values_prints_dates_and_numbers`. `hot_view.rs`: `the_hot_view_orders_by_a_time_term_and_keeps_revisit_due_first`. `read.rs` or `cli_box.rs`: `list_orders_by_a_status_since_term_newest_first` (readme `rank: [-status_since]`, three entries with distinct `status_since`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::ranking lifecycle::hot_view boxes::read` and `scripts/with-slot.sh cargo test --test cli_box -- status_since` → FAIL.
- [ ] **Step 3: Implement** the comparator. One key part per term holding `missing` and a total-ordered value; a number compares by `f64::total_cmp`, a date by days since the Unix epoch, an enum by its declared position; descending flips the value, never the `missing` flag, so missing stays last. Update the `rank_key` and `rank_values` callers in `read.rs` and `hot_view.rs` (including `suspect_entry`). Update the `list` help text, the `rank` line of `harness.md`, and any other place that says `rank` names enum fields (grep `enum fields` under `src/` and `docs/`). Keep `CARD` within 1150 bytes (the `core.rs` tests check it).
- [ ] **Step 4: Run** the commands of Step 2 plus `scripts/with-slot.sh cargo test --lib -- lifecycle:: boxes::` → PASS.
- [ ] **Step 5: Commit** `feat(boxes): list and the hot view order by a time field, a number or a date`.

## After the tasks

The final review reads the whole branch. Before merge: rebase onto `experiments`, run the gate once (`./scripts/gate.sh`), then tell the eval-harness session (`albert:125830`) that `number`, `date` and the new `rank:` exist.
