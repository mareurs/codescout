# Judge every anchored kind a box declares: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a box that lists a kind in the new readme key `judged_kinds` gets that kind judged by its anchors in `check`, the hot view, the open view and `codescout box <key> decisions`.

**Architecture:** the schema gains `judged_kinds` and `judged()`. A new `judge::assess_anchors` judges a non-decision entry by its anchors alone. `box_views` takes the kinds to keep, `reports` judges each held entry by its kind, and the two guards that skip a box without decisions read `judged()` instead.

**Tech Stack:** Rust, the lifecycle loaders, `cargo test` with `tests/cli_box.rs`.

**Spec:** `docs/superpowers/specs/2026-11-26-judge-anchored-kinds-design.md`

## Global Constraints

- The key is `judged_kinds`. Absent or empty means `["decision"]`. A box that does not set it behaves exactly as today.
- `judged()` returns the kinds of `judged_kinds` that `anchored()` also lists. `unjudgeable()` returns the others.
- A non-decision kind is judged by its anchors alone: no citation reason, no `supersedes_target_live` note.
- `in_force` is unchanged (status names `superseded` and `dropped`).
- Only `codescout box <key> decisions` lists a kind other than `decision`. The root all-box `decisions`, `decisions --at`, `timeline` and `in_force_at` stay decision-only.
- The text line of a non-decision entry carries `(<kind>) ` after `[[key]] `. A decision line has no marker. The JSON of each `decisions` entry gains `"kind"`.
- The empty text `decisions: no box holds a decision` does not change. No remedy text is added to a reason.
- The `check` findings for `judged_kinds` go into the `problems` list. A kind that `entry_kinds` does not declare stays a load error (`parse_kind_list`).
- No data migration. Nothing is pushed. Every code commit subject ends with `(judge anchored kinds, Task N)`.
- Write all text in English.

## Review Focus

- A law with status `superseded` or `dropped` is not judged and is counted as hidden.
- A box with `judged_kinds: [law]` and also a `decision` entry judges the law and not the decision (the list replaces the default).
- `judged_kinds` names a kind that `anchored_kinds` lacks: no panic, the kind is not judged, `check` has one finding.
- A law with no anchor reads `unanchored` and is never suspect.
- A law that carries a `**Supersedes:**` line gets no "still in force" note.

## Task 1: the `judged_kinds` key

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs`
- Test: the `tests` module of the same file (helper `laws(extra)`, `LAWS`, `fm`)

**Interfaces:**
- Produces: `pub const KEY_JUDGED_KINDS: &str = "judged_kinds"`; field `CollectionSchema.judged_kinds: Vec<String>`; `pub fn judged(&self) -> Vec<&str>`; `pub fn unjudgeable(&self) -> Vec<&str>`.

- [ ] **Step 1: Write the failing tests.**
  - `judged_kinds_are_read_and_absent_is_empty`: `laws("judged_kinds: [law]\n").unwrap().judged_kinds == ["law"]`; `laws("").unwrap().judged_kinds.is_empty()`.
  - `judged_defaults_to_decision_and_keeps_only_the_anchored_kinds`: a schema of kind `decision` with no key gives `judged() == ["decision"]`; `laws("anchored_kinds: [law]\njudged_kinds: [law, gotcha]\n")` gives `judged() == ["law"]` and `unjudgeable() == ["gotcha"]`; `laws("judged_kinds: [rule]\n")` is `Err` with a `Malformed { key: "judged_kinds" }` whose detail names `rule`, `law` and `gotcha`; `laws("judged_kinds: law\n")` is `Err` (not a list).
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --lib -- judged_kinds judged_defaults`. Expected: FAIL, the field does not exist.
- [ ] **Step 3: Implement.** Add `KEY_JUDGED_KINDS` to the key constants and to the list of known keys (the array that holds `KEY_ANCHORED_KINDS`). Add the field with a doc comment. Parse it with `parse_kind_list(fm, KEY_JUDGED_KINDS, entry_kinds.as_deref(), &mut errs)` and pass it to the one `CollectionSchema { .. }` constructor. `judged()` returns `["decision"]` when `judged_kinds` is empty, else the kinds of `judged_kinds` that are in `anchored()`, in `judged_kinds` order. `unjudgeable()` returns those of `judged_kinds` not in `anchored()`.
- [ ] **Step 4: Run the schema tests.** Run: `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle::schema`. Expected: PASS, no other test changed.
- [ ] **Step 5: Commit.** `git add -- src/librarian/lifecycle/schema.rs`, then `git commit -m "feat(schema): the judged_kinds readme key (judge anchored kinds, Task 1)" -- src/librarian/lifecycle/schema.rs`.

## Task 2: `judge::assess_anchors`

**Files:**
- Modify: `src/librarian/lifecycle/timeline/mod.rs`
- Test: `src/librarian/lifecycle/timeline/tests.rs` (helpers `set`, `dec`, `anchors`, `tree`, `hash_of`, `meta_of`, as in `anchor_reasons_names_a_changed_and_a_gone_anchor_and_nothing_for_a_fresh_one`)

**Interfaces:**
- Consumes: `anchor_reasons(meta: &EntryMeta, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> Vec<Reason>`.
- Produces: `pub fn assess_anchors(meta: &EntryMeta, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> State`.

- [ ] **Step 1: Write the failing test** `assess_anchors_is_suspect_for_a_stale_anchor_fresh_for_a_match_and_unanchored_for_none`: one entry with anchors `src/a.rs` (hash `1`) and `src/b.rs` (hash `2`), hashed as `1` and `9`: `State::Suspect(vec![Reason::AnchorChanged { target: "src/b.rs" }])`. The same entry hashed `1` and `2`: `State::Fresh`. An entry with no anchors: `State::Unanchored`.
- [ ] **Step 2: Run it.** Run: `scripts/with-slot.sh cargo test --lib -- assess_anchors_is`. Expected: FAIL, not defined.
- [ ] **Step 3: Implement** `assess_anchors` next to `assess`, with a doc comment that says it judges any entry by its anchors alone: `Suspect(reasons)` when `anchor_reasons` is not empty, else `Unanchored` when `meta.anchors` is empty, else `Fresh`.
- [ ] **Step 4: Run the timeline tests.** Run: `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle::timeline`. Expected: PASS.
- [ ] **Step 5: Commit** both files by pathspec, subject `feat(timeline): assess_anchors judges any entry by its anchors (judge anchored kinds, Task 2)`.

## Task 3: the seam: views, reports, text and JSON

**Files:**
- Modify: `src/cli/boxes/timeline.rs`
- Test: its `tests` module (helpers `decision`, `path`, `set`, `anchored`, `only`, `hash_of`, `fixture`, `tree`)

**Interfaces:**
- Consumes: `judge::assess_anchors` (Task 2), `load::DECISION_KIND`.
- Produces: `fn box_views<'a>(set: &'a DocSet, only: Option<&Only>, kinds: &[&str]) -> Vec<BoxView<'a>>`; `Line.kind: String`; a module constant `DECISIONS: [&str; 1] = [load::DECISION_KIND]` for the decision-only callers.

- [ ] **Step 1: Write the failing tests.** Add a test helper `law(title, status, created, extra)` beside `decision` (same frontmatter, `entry_kind: law`).
  - `a_box_view_keeps_only_the_kinds_it_is_given`: one box `l` holding a decision and a law; `box_views(.., Some(&only("l")), &["decision"])` holds the decision only, `&["law"]` the law only, `&["decision", "law"]` both.
  - `a_law_is_judged_by_its_anchors_alone_and_marked_in_the_text`: one law anchored on `src/a.rs` (hash `1`), judged with a hash of `2`. `decisions_text` equals `"decisions: l (docs/boxes/l/l): 1 in force, 1 suspect, 0 hidden (superseded or dropped)\n- [[2026-11-01-keep]] (law) in-force since 2026-11-01, suspect: Keep it\n    anchor src/a.rs changed\n"`.
  - `a_law_that_left_force_is_hidden_and_a_law_without_anchors_is_unanchored`: a `superseded` law is counted in `hidden`; a law with no anchors reads `unanchored`.
  - `a_law_with_a_supersedes_line_gets_no_still_in_force_note`: a law whose body names a live law on a `**Supersedes:**` line has `notes` empty (mimic the label syntax of `a_supersession_whose_target_is_still_in_force_is_a_note_not_a_reason`).
  - `decisions_json_carries_the_kind_of_each_entry`: a decision and a law in one box give `"kind": "decision"` and `"kind": "law"`.
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::timeline`. Expected: FAIL to compile (`box_views` takes two arguments).
- [ ] **Step 3: Implement.** `box_views` keeps a held entry when `kinds` contains `meta.entry_kind`, and its doc comment says so. `Line` gains `kind` (the entry's kind). In `reports`, an entry of kind `decision` is judged by `judge::assess` with the notes it has today; any other kind by `judge::assess_anchors(h.meta, hash)` with empty `notes`. `decisions_text` writes `({kind}) ` after `[[key]] ` when the kind is not `decision`. `decisions_json` adds `"kind"` and its doc comment names it. Every existing caller of `box_views` (production and tests) passes `&DECISIONS`.
- [ ] **Step 4: Run the file's tests.** Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::timeline`. Expected: PASS, no existing assertion changed.
- [ ] **Step 5: Commit** by pathspec, subject `feat(box): reports judge a held entry by its kind (judge anchored kinds, Task 3)`.

## Task 4: the guards and the verbs

**Files:**
- Modify: `src/cli/boxes/timeline.rs`, `src/cli/boxes/open.rs`
- Test: `tests/cli_box.rs`; `src/cli/boxes/timeline.rs` tests for `judge_box_with`

**Interfaces:**
- Consumes: `CollectionSchema::judged()` (Task 1); `box_views(.., kinds)` (Task 3).
- Produces: `pub fn box_decision_counts(root: &Path, loaded: &LoadedCollection) -> Option<(usize, usize)>` (its one caller is `open.rs`); `load_scope(..) -> Result<(DocSet, Option<Only>, Vec<String>)>`, the third element being the judged kinds of the named box and `["decision"]` for `None`.

- [ ] **Step 1: Write the failing tests.**
  - In `timeline.rs`, `a_box_that_judges_a_law_judges_it_and_one_that_does_not_never_loads`: a box `s` whose readme lists `entry_kinds: [law]`, `anchored_kinds: [law]`, `judged_kinds: [law]` and a law anchored on `src/a.rs`: `judge_box_with(&loaded, || Ok(docs), &|_| hash_of('2'))` gives one `Judged` with `reasons == ["anchor src/a.rs changed"]`. The same box without `judged_kinds` gives an empty list and its loader closure panics if called.
  - In `tests/cli_box.rs`, change `law_repo()` to `law_repo_with(readme: &str)` and keep `law_repo()` as `law_repo_with(LAW_BOX)`. Add `JUDGED_LAW_BOX`, `LAW_BOX` plus the line `judged_kinds: [law]`. Add:
    - `a_stale_law_is_judged_when_the_readme_lists_judged_kinds`: `box l decisions` exits 0 and its text holds `(law)`, `suspect` and `anchor src/lib.rs#beta changed`.
    - `without_judged_kinds_a_law_is_not_judged`: on `LAW_BOX`, `box l decisions` holds `0 in force, 0 suspect`, and `box l check` does not hold `suspect decisions`.
    - `check_the_open_view_and_the_hot_view_flag_a_stale_law`: on `JUDGED_LAW_BOX`, `box l check` holds `suspect decisions (1)`; `box l` holds `decisions: 1 in force, 1 suspect (codescout box l decisions)` and `SUSPECT: anchor src/lib.rs#beta changed`.
    - `the_root_decisions_view_and_decisions_at_list_no_law`: on `JUDGED_LAW_BOX`, the root `decisions` prints `decisions: no box holds a decision`, and `box l decisions --at 2026-12-31` does not hold the law's title.
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --lib -- a_box_that_judges_a_law` and `scripts/with-slot.sh cargo test --test cli_box -- law`. Expected: FAIL (the guards skip a box without decisions).
- [ ] **Step 3: Implement.** In `judge_box_with`, `holds` is true when a node entry's kind is in `loaded.schema().judged()`; `box_views` gets those kinds; an entry of kind `decision` keeps today's judgement and `live_targets`, any other kind gets `judge::assess_anchors` and empty `live_targets`. `box_decision_counts` takes `&LoadedCollection` and passes `loaded.schema().judged()` to `box_views`. In `open.rs` the guard is true when `schema.entry_kinds` holds one of `schema.judged()`, and the call passes `&loaded`. `load_scope` returns the third element. `decisions()` uses it for `box_views` and `reports`, but passes `&DECISIONS` when `--at` is given. `timeline()` ignores the third element and passes `&DECISIONS`.
- [ ] **Step 4: Run both files, then the open and check tests.** Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes` and `scripts/with-slot.sh cargo test --test cli_box`. Expected: PASS for all.
- [ ] **Step 5: Commit** the three source files and `tests/cli_box.rs` by pathspec, subject `feat(box): judge, count and flag every judged kind (judge anchored kinds, Task 4)`.

## Task 5: the `check` findings, the readme, the doc line, the gate

**Files:**
- Modify: `src/cli/boxes/check.rs`, `docs/boxes/knowledge/laws/readme.md`, `.codescout/harness.md`
- Test: `src/cli/boxes/check.rs` tests (`Repo::new()`, `r.write`, `findings(r.0.path(), "l")`)

**Interfaces:**
- Consumes: `CollectionSchema::unjudgeable()`, `.judged_kinds`, `.statuses`.
- Produces: a private `fn judged_kind_problems(schema: &CollectionSchema) -> Vec<String>` whose lines `findings` appends to `problems`.

- [ ] **Step 1: Write the failing tests.**
  - `a_judged_kind_outside_anchored_kinds_is_a_finding_and_the_box_still_loads`: readme `entry_kinds: [law, note]`, `anchored_kinds: [law]`, `judged_kinds: [note]`, statuses with `superseded` and `dropped`. `findings(..).unwrap().problems` holds exactly one line, and it names `judged_kinds` and `note`.
  - `a_box_that_judges_a_kind_and_declares_neither_ending_status_is_a_finding`: `judged_kinds: [law]`, statuses `{new: open, done: terminal}`: one problem naming `superseded` and `dropped`.
  - `a_box_without_judged_kinds_gets_neither_finding`: the `DECISION_README` shape with statuses `{open: open, done: terminal}`: `problems` is empty.
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::check`. Expected: FAIL, the first two find no problem.
- [ ] **Step 3: Implement.** `judged_kind_problems` gives one line per `unjudgeable()` kind (`judged_kinds lists `{kind}`, which anchored_kinds does not list: the box cannot judge it; add it to anchored_kinds or remove it`). It gives one more line when `judged_kinds` is not empty and `statuses` holds neither `superseded` nor `dropped` (`the box judges {kinds} but declares neither `superseded` nor `dropped`: no entry ever leaves force`). `findings` extends `problems` with them from `loaded.schema()`. Add `judged_kinds: [law, gotcha]` to the front matter of `docs/boxes/knowledge/laws/readme.md` (the keys there are in alphabetical order). In `.codescout/harness.md`, after the `memory_kinds` sentence (line 34), add one sentence: the readme key `judged_kinds` (default `[decision]`) names the anchored kinds that `check`, the hot view, the open view and `codescout box <key> decisions` judge by their anchors (laws: `[law, gotcha]`).
- [ ] **Step 4: Run the gate.** Run: `./scripts/gate.sh`. Expected: it ends green. A failure of a test that this change does not touch goes into the report by name.
- [ ] **Step 5: Commit** by pathspec, subject `feat(box): check names a judged kind it cannot judge; laws judge law and gotcha (judge anchored kinds, Task 5)`.
- [ ] **Step 6 (operator): live check.** After `./scripts/rb.sh` and `/mcp`, run `codescout box laws decisions` and `codescout box laws check`. Expected: every flagged law names a changed or gone anchor. The 11 anchored laws bound the count.
