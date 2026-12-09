---
id: '9628d3c6839469b0'
kind: plan
status: draft
title: Box Timeline Implementation Plan
---

# Box Timeline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every box shows the decisions in force (fresh, suspect or unanchored), their history across boxes, and writes supersessions and reaffirmations as committed text.

**Architecture:** A decision is a lifecycle entry of kind `decision`. A pure timeline module (`src/librarian/lifecycle/timeline/`) judges force, suspect reasons, chains and history items over parsed documents; a thin I/O layer builds a key index from tracked markdown file names and hashes anchor targets from the working tree. Read verbs need nothing new from the write side; the write verbs `supersede` and `reaffirm` build on box core part 2 and reach the file only through the `DocDoor`.

**Tech Stack:** Rust (`codescout` crate), tree-sitter via `crate::ast`, `sha2`, `chrono`, `serde_json`; tests with `cargo test` / `cargo nextest`, e2e in `tests/cli_box.rs`.

**Spec:** `docs/superpowers/specs/2026-11-22-box-timeline-design.md` (id `353f290fcec8794c`). Read it before any task. Session log: the box `knowledge-log/box-timeline-session-log` (`codescout box knowledge-log/box-timeline-session-log`; entries W-1, F-1, F-2).

## Global Constraints

- The file is the record, a commit is transport: every timeline fact is committed markdown; no catalog row, sidecar or event holds one.
- A decision is in force unless its status is `superseded` or `dropped` (operator decision 5). Archiving does not end a decision (decision 6). Dates only, no time of day (decision 7).
- Staleness is computed at read time and never written. A read changes no file.
- No caller supplies a hash: the binary computes every hash, at write time from a file equal to `HEAD`, at read time from the working tree.
- Anchor item grammar, one YAML string per item: `<target> sha256:<64 lowercase hex>`; target forms `path#name_path`, `path#heading` (`.md` only), `path`.
- Hash: SHA-256 of the target text after CRLF and lone CR become LF and trailing whitespace is removed from each line.
- Suspect propagates one level only.
- A key that resolves to two or more documents is never guessed.
- Box refusals start `NOT DONE —` or `NOT SHOWN —` and exit 2 (existing box rule).
- The core card (`CARD`, `src/cli/boxes/core.rs`) stays at most 800 bytes; its test holds the number.
- Write verbs are refused in a linked worktree (part 2 rule, inherited).
- Tasks 6 to 8 start only after branch `feat/box-core-part-2-20261121` is merged into `experiments`; rebase this branch onto it first.
- Commit sequence of this shared checkout: stage by path, read `git diff --cached --name-only` and the diff in separate calls, then `git commit -m "…" -- <paths>` (`docs/conventions/shared-checkout-commit-sequence.md`). In a linked worktree: targeted tests per commit, the full `./scripts/gate.sh` once at integration (`CLAUDE.md` § Development Commands).

## Review Focus

1. **`reaffirm` twice on one day by one session** must succeed and re-hash the anchors; `apply_status` skips a log item equal to the last one, so a status-only update may change no frontmatter. Test in Task 7.
2. **A supersession cycle or self-citation** (`A` supersedes `B` and `B` supersedes `A` by hand; a decision that rests on itself) must not loop in `chain` or in reason 3. Test in Task 4.
3. **Two symbols with one `name_path`** (two `impl` blocks with `new`, a Python overload) cannot pick one: refused at write time naming both start lines, `AnchorGone("2 symbols match")` at read time. Test in Task 1.
4. **A cited key that names no document** (a deleted or renamed decision): a reasonable reader expects suspicion, not silence. Reason `RestsOnMissing` (spec writer's call 10). Test in Task 4.
5. **Supersede into or out of an archived stream folder, and within one box**: both must work, and a box without `superseded: terminal` must be refused with the readme line to add. Test in Task 7.

---

### Task 1: Anchor targets, items and the hasher

**Files:**
- Create: `src/librarian/lifecycle/anchor.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (add `pub mod anchor;`)
- Test: in-file `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `crate::ast::extract_symbols_from_text(text: &str, path: &Path) -> Result<Vec<SymbolInfo>>`; `crate::ast::detect_language`; `crate::librarian::preview::headings::parse(body: &str) -> Vec<Heading>` (`level`, `text`, 1-indexed `line`); `sha2::Sha256`.
- Produces:
  - `pub const KEY_ANCHORS: &str = "anchors";`
  - `pub enum AnchorTarget { Symbol { path: String, name_path: String }, Heading { path: String, heading: String }, File { path: String } }` with `pub fn path(&self) -> &str` and `Display` giving the target form back.
  - `pub fn parse_target(s: &str) -> Result<AnchorTarget, AnchorError>`: split at the first `#`; a `.md` path with a fragment is `Heading`, any other path with a fragment is `Symbol`; no `#` is `File`. Refuse an empty path or fragment, an absolute path, a `..` component, whitespace in the path.
  - `pub struct Anchor { pub target: AnchorTarget, pub hash: String }` with `pub fn render(&self) -> String` and `pub fn parse(item: &str) -> Option<Anchor>` (inverse of `render`, splitting at the last ` sha256:`).
  - `pub fn normalise(text: &str) -> String`
  - `pub fn target_text(source: &str, target: &AnchorTarget) -> Result<String, AnchorError>` (pure: `source` is the file text).
  - `pub fn hash_text(text: &str) -> String` = lowercase hex SHA-256 of `normalise(text)`.
  - `pub enum AnchorError { BadForm(String), NoGrammar { path: String }, SymbolNotFound { name_path: String }, SymbolAmbiguous { name_path: String, lines: Vec<u32> }, HeadingNotFound { heading: String }, HeadingAmbiguous { heading: String, lines: Vec<usize> } }` with `Display` texts that name the target.

- [ ] **Step 1: Write the failing tests**

```rust
const RS: &str = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n\nstruct S;\nimpl S {\n    fn new() -> S { S }\n}\n";

#[test] fn a_change_in_the_anchored_symbol_changes_its_hash_and_a_change_elsewhere_does_not() {
    let t = parse_target("src/x.rs#alpha").unwrap();
    let h0 = hash_text(&target_text(RS, &t).unwrap());
    let other = RS.replace("    2\n", "    3\n");
    assert_eq!(hash_text(&target_text(&other, &t).unwrap()), h0);
    let mine = RS.replace("    1\n", "    9\n");
    assert_ne!(hash_text(&target_text(&mine, &t).unwrap()), h0);
}
#[test] fn crlf_and_trailing_whitespace_do_not_change_the_hash() {
    let t = parse_target("src/x.rs#alpha").unwrap();
    let crlf = RS.replace('\n', "\r\n").replace("    1", "    1   ");
    assert_eq!(hash_text(&target_text(&crlf, &t).unwrap()), hash_text(&target_text(RS, &t).unwrap()));
}
#[test] fn a_method_is_found_by_its_name_path() {
    assert!(target_text(RS, &parse_target("src/x.rs#S/new").unwrap()).unwrap().contains("fn new"));
}
#[test] fn a_renamed_symbol_is_not_found() {
    let e = target_text(&RS.replace("alpha", "gamma"), &parse_target("src/x.rs#alpha").unwrap()).unwrap_err();
    assert!(matches!(e, AnchorError::SymbolNotFound { .. }));
}
#[test] fn two_symbols_with_one_name_path_are_ambiguous_and_name_both_lines() {
    let two = "struct S;\nimpl S { fn new() -> S { S } }\nimpl S { fn new() -> S { S } }\n";
    let e = target_text(two, &parse_target("src/x.rs#S/new").unwrap()).unwrap_err();
    assert!(matches!(e, AnchorError::SymbolAmbiguous { ref lines, .. } if lines.len() == 2));
}
#[test] fn a_heading_section_runs_to_the_next_heading_of_its_level_or_higher() {
    let md = "# T\n\n## A\n\na\n\n### A1\n\nx\n\n## B\n\nb\n";
    let s = target_text(md, &parse_target("d/x.md#A").unwrap()).unwrap();
    assert!(s.contains("A1") && s.contains('x') && !s.contains("## B"));
}
#[test] fn a_symbol_fragment_on_a_file_with_no_grammar_is_refused() {
    assert!(matches!(target_text("x", &parse_target("a.txt#f").unwrap()).unwrap_err(), AnchorError::NoGrammar { .. }));
}
#[test] fn an_item_renders_and_parses_back() {
    let a = Anchor { target: parse_target("src/x.rs#S/new").unwrap(), hash: "a".repeat(64) };
    assert_eq!(Anchor::parse(&a.render()), Some(a.clone()));
    assert_eq!(a.render(), format!("src/x.rs#S/new sha256:{}", "a".repeat(64)));
    assert_eq!(Anchor::parse("src/x.rs sha256:XYZ"), None);
}
#[test] fn bad_target_forms_are_refused() {
    for s in ["", "#f", "src/x.rs#", "/abs.rs", "../up.rs", "a b.rs"] {
        assert!(parse_target(s).is_err(), "{s}");
    }
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::anchor`
Expected: FAIL to compile (module and items not defined).

- [ ] **Step 3: Implement the items listed under Produces in `src/librarian/lifecycle/anchor.rs`**

`target_text` for `Symbol`: `extract_symbols_from_text(source, Path::new(path))`, walk the symbols and their `children` recursively, keep those whose `name_path == name_path`; one match gives its lines (read the `SymbolInfo` doc for the line base and pin it with the tests above); none is `SymbolNotFound`; two or more is `SymbolAmbiguous` with their start lines. A language `detect_language` maps to no grammar is `NoGrammar`. `Heading`: headings from `headings::parse`, match on trimmed `text`; the section ends before the next heading with `level <=` the match's level, or at end of text; two matches is `HeadingAmbiguous`. `File`: the whole text.

- [ ] **Step 4: Run the tests to see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::anchor`
Expected: PASS (9 tests).

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/anchor.rs src/librarian/lifecycle/mod.rs
git commit -m "feat(timeline): anchor targets, items and the symbol, heading and file hasher" -- src/librarian/lifecycle/anchor.rs src/librarian/lifecycle/mod.rs
```

### Task 2: `anchors` as the eighth reserved frontmatter key

**Files:**
- Modify: `src/librarian/lifecycle/entry.rs:21-29` (`RESERVED`), `EntryMeta` (L51-66), `EntryError` (L71-80), `parse_entry` (L110-240)
- Modify: `src/librarian/lifecycle/write.rs` (new `set_anchors`)
- Test: `src/librarian/lifecycle/entry.rs` tests, `src/librarian/lifecycle/write/tests.rs`

**Interfaces:**
- Consumes: Task 1 `Anchor`, `KEY_ANCHORS`; `write::edit_doc(doc, edit) -> Result<String, Vec<WriteProblem>>`.
- Produces:
  - `RESERVED: [&str; 8]` ending in `KEY_ANCHORS`.
  - `EntryMeta.anchors: Vec<Anchor>` (empty when the key is absent).
  - `EntryError::BadAnchor(usize)` (1-based item number; `Display` names `anchors`).
  - `pub fn set_anchors(doc: &str, anchors: &[Anchor]) -> Result<String, Vec<WriteProblem>>` in `write.rs`: writes the list in the given order; an empty slice removes the key.

- [ ] **Step 1: Write the failing tests**

```rust
// entry.rs tests
#[test] fn anchors_are_parsed_in_order_and_kept_out_of_fields() {
    let h = "a".repeat(64);
    let e = parse_entry(&fm(&format!("{BASE}status: open\nanchors:\n- 'src/a.rs#f sha256:{h}'\n- 'scripts/g.sh sha256:{h}'\n"))).unwrap();
    assert_eq!(e.anchors.len(), 2);
    assert_eq!(e.anchors[1].target.path(), "scripts/g.sh");
    assert!(!e.fields.contains_key("anchors"));
}
#[test] fn a_bad_anchor_item_is_numbered_from_one() {
    let errs = parse_entry(&fm(&format!("{BASE}status: open\nanchors:\n- 'src/a.rs sha256:{}'\n- 'nonsense'\n", "a".repeat(64)))).unwrap_err();
    assert!(errs.iter().any(|e| matches!(e, EntryError::BadAnchor(2))), "{errs:?}");
}
#[test] fn an_entry_without_anchors_has_an_empty_list() { /* BASE + status: open → anchors.is_empty() */ }

// write/tests.rs
#[test] fn set_anchors_writes_then_an_empty_list_removes_the_key() { /* set two, re-read with read_entry: 2; set &[]: text has no "anchors:" */ }
#[test] fn anchors_is_refused_as_a_field_on_create_and_update() {
    // NewEntry with fields {"anchors": [...]} → render_entry Err contains WriteProblem::FieldReserved("anchors")
    // apply_fields via update_entry with {"anchors": ...} → FieldReserved("anchors")
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::entry lifecycle::write`
Expected: FAIL (no `anchors` field, no `BadAnchor`, no `set_anchors`).

- [ ] **Step 3: Implement**

`parse_entry` reads `anchors` as a YAML list of strings, each through `Anchor::parse`. A value that is not a list of strings is reported the way `BadLog` reports it for `log`: read `a_log_that_is_not_a_list_of_items_is_an_error_that_names_log` and mirror its numbering. `set_anchors` goes through `edit_doc` and writes YAML strings so a target with `#` stays one scalar.

- [ ] **Step 4: Run the tests to see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::`
Expected: PASS, and no other `lifecycle::` test fails (the seventh-name tests that count `RESERVED` change to eight; update them, do not delete them).

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/entry.rs src/librarian/lifecycle/write.rs src/librarian/lifecycle/write/tests.rs
git commit -m "feat(timeline): anchors is a reserved entry key, parsed and written by the lifecycle layer only" -- src/librarian/lifecycle/entry.rs src/librarian/lifecycle/write.rs src/librarian/lifecycle/write/tests.rs
```

### Task 3: The key index and the decision document set (I/O layer)

**Files:**
- Create: `src/librarian/lifecycle/timeline/mod.rs` (module root; declares `pub mod load;` and, in Task 4, the pure items)
- Create: `src/librarian/lifecycle/timeline/load.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (`pub mod timeline;`)
- Test: in-file tests with `tempfile` checkouts (`git init` in the temp dir), plus one `#[ignore]` measurement test

**Interfaces:**
- Consumes: `crate::librarian::identity::key::key_of(rel_path) -> Result<Key, KeyError>`; `crate::librarian::lifecycle::layout::place(rel) -> Option<Result<Placement, PlacementError>>` (`Placement.collection`, `.collection_dir`, `.role`, `.archived`); `crate::librarian::frontmatter::parse`; `entry::parse_entry`; `relations::{relations, is_backward, Relation}`; Task 1 `AnchorTarget`, `target_text`, `hash_text`.
- Produces:
  - `pub struct KeyIndex` with `pub fn from_paths<I: IntoIterator<Item = String>>(paths: I) -> KeyIndex`, `pub fn resolve(&self, key: &Key) -> Resolution`, and `pub enum Resolution<'a> { One(&'a str), Many(Vec<&'a str>), None }`.
  - `pub fn tracked_markdown(root: &Path) -> anyhow::Result<Vec<String>>`: `git -C <root> ls-files -z -- '*.md'`, repo-relative, `/`-separated. A root with no git repository is an error that names `git init` (operator decision of 2026-11-18: every project has git).
  - `pub struct Doc { pub key: Key, pub rel_path: String, pub placement: Option<Placement>, pub meta: Option<EntryMeta>, pub relations: Vec<Relation>, pub closed: Option<NaiveDate> }` (`meta` is `Some` only when the frontmatter parses as an entry; `closed` is the frontmatter `closed` date of any document).
  - `pub struct DocSet { pub docs: BTreeMap<String, Doc>, pub index: KeyIndex }` keyed by `rel_path`, with `pub fn doc_of(&self, key: &Key) -> Result<&Doc, Resolution>` (`Err` unless exactly one path) and `pub fn is_decision(doc: &Doc) -> bool` (`meta.entry_kind == "decision"`).
  - `pub fn load_for_box(root: &Path, box_dirs: &[String]) -> anyhow::Result<DocSet>`: every `.md` entry under each of `box_dirs` (live and its `archive/` part), then every document their relations cite, then every document those cited decisions cite (one more level, for reason 3), then the successor named by each `**Superseded by:**` line. Parses only those files.
  - `pub fn load_all_decision_boxes(root: &Path) -> anyhow::Result<DocSet>`: the same with `box_dirs` = every collection folder under `docs/trackers/{ledgers,streams,temp}` and their `archive/` folders.
  - `pub enum AnchorState { Hash(String), Gone(String) }` and `pub fn hash_in_worktree(root: &Path, t: &AnchorTarget) -> AnchorState`: reads `root.join(t.path())`; a missing file is `Gone("file is missing")`; an `AnchorError` is `Gone(<its Display>)`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_key_with_two_files_resolves_to_many_and_a_unique_key_to_one() {
    let ix = KeyIndex::from_paths(["docs/a/x.md".into(), "docs/b/x.md".into(), "docs/c/y.md".into()]);
    assert!(matches!(ix.resolve(&k("x")), Resolution::Many(v) if v.len() == 2));
    assert!(matches!(ix.resolve(&k("y")), Resolution::One("docs/c/y.md")));
    assert!(matches!(ix.resolve(&k("z")), Resolution::None));
}
#[test] fn load_for_box_follows_a_citation_into_another_box_and_one_level_further() {
    // temp git repo: ledgers/l (readme declares decision + superseded: terminal) with A rests on [[b]];
    // streams/s with B rests on [[c]]; ledgers/m with C rests on [[d]]; D anywhere. git add all.
    // load_for_box(root, ["docs/trackers/ledgers/l"]) holds A, B, C and not D.
}
#[test] fn an_untracked_markdown_file_is_not_in_the_index() { /* write file, do not git add; resolve → None */ }
#[test] fn hash_in_worktree_reads_the_uncommitted_text() { /* commit fn, edit file, hash differs from hash of committed text */ }
#[test] fn a_root_without_git_names_git_init() { /* tempdir, no init → Err contains "git init" */ }
#[test] #[ignore] fn measure_load_all_decision_boxes_on_this_repository() {
    // prints: tracked .md count, ms for tracked_markdown + KeyIndex, ms for load_all_decision_boxes
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::timeline::load`
Expected: FAIL to compile.

- [ ] **Step 3: Implement the items listed under Produces**

Only a citation with `repo: None` is followed (as `local_target`, `checks.rs:263`). A cited key that resolves to `Many` or `None` adds no document; Task 4 reads the `Resolution` again to name the reason.

- [ ] **Step 4: Run the tests to see them pass, then the measurement once**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::timeline::load`
Expected: PASS (5 tests, 1 ignored).
Run: `scripts/with-slot.sh cargo test --release --lib lifecycle::timeline::load::tests::measure_load_all_decision_boxes_on_this_repository -- --ignored --nocapture`
Expected: three printed numbers. Write them into the spec's "Not verified" section as measured, with the commit. **Rule for Task 8:** when `load_for_box` of the largest box takes more than 300 ms in the release build, the hot view uses same-box documents only (spec D5).

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/timeline/ src/librarian/lifecycle/mod.rs docs/superpowers/specs/2026-11-22-box-timeline-design.md
git commit -m "feat(timeline): key index over tracked markdown and the decision document set; measured cost" -- src/librarian/lifecycle/timeline/ src/librarian/lifecycle/mod.rs docs/superpowers/specs/2026-11-22-box-timeline-design.md
```

### Task 4: The timeline judgements (pure)

**Files:**
- Modify: `src/librarian/lifecycle/timeline/mod.rs`
- Test: `src/librarian/lifecycle/timeline/tests.rs` (`#[cfg(test)] mod tests;`), fixtures built as `DocSet` values in memory, no checkout

**Interfaces:**
- Consumes: Task 3 `DocSet`, `Doc`, `Resolution`, `AnchorState`; Task 1 `AnchorTarget`; `LogItem`/`LogEvent` (`src/librarian/lifecycle/log.rs`).
- Produces:
  - `pub fn in_force(meta: &EntryMeta) -> bool` (status is neither `superseded` nor `dropped`).
  - `pub fn left_force_on(meta: &EntryMeta) -> Option<NaiveDate>` (first `log` item whose new status is `superseded` or `dropped`; else `meta.closed` when the status is one of them; else `None`).
  - `pub enum Ended { SupersededBy(Option<Key>), Dropped, Closed(NaiveDate) }`
  - `pub enum Reason { AnchorChanged { target: String }, AnchorGone { target: String, why: String }, RestsOnEnded { key: Key, how: Ended }, RestsOnAmbiguous { key: Key, count: usize }, RestsOnMissing { key: Key }, RestsOnSuspect { key: Key } }` with `Display` texts: `anchor <target> changed`, `anchor <target> is gone: <why>`, `rests on [[k]], which was superseded by [[n]]` / `which was dropped` / `which closed <date>`, `rests on [[k]], which names <n> documents`, `rests on [[k]], which names no document`, `rests on [[k]], which is suspect`.
  - `pub enum State { Fresh, Unanchored, Suspect(Vec<Reason>) }`
  - `pub fn assess(set: &DocSet, key: &Key, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> State` (`key` must name a decision in force; reasons 1, 2 and the ambiguous and missing citations come first, then reason 3 by assessing each cited decision without reason 3).
  - `pub fn successor(doc: &Doc) -> Option<Key>` (the target of a `**Superseded by:**` line).
  - `pub fn chain(set: &DocSet, key: &Key) -> Vec<Key>` (predecessors through `**Supersedes:**`, the key, successors through `**Superseded by:**`; oldest first; each key at most once).
  - `pub enum ItemKind { Created { status: String }, Changed { from: String, to: String }, Confirmed { status: String }, SupersededBy { by: Key } }` and `pub struct Item { pub date: NaiveDate, pub key: Key, pub collection: Key, pub kind: ItemKind }`
  - `pub fn items(set: &DocSet, boxes: Option<&[Key]>, since: Option<NaiveDate>) -> Vec<Item>` (decisions only; sorted by `(date, key)`, and within one entry in log order).
  - `pub fn in_force_at(set: &DocSet, boxes: Option<&[Key]>, date: NaiveDate) -> Vec<Key>`.
  - `pub fn supersedes_target_live(set: &DocSet, key: &Key) -> Vec<Key>` (targets of the decision's `**Supersedes:**` lines that are still in force).

`RestsOnMissing` is the zero-match twin of the ambiguous-key rule (spec D4, writer's call 10; Review Focus 4).

- [ ] **Step 1: Write the failing tests**

Each test builds a `DocSet` with a helper `set(docs: &[(&str /*rel_path*/, &str /*text*/)])` that parses as Task 3 does, and passes `hash = |t| fixed[t.to_string()]`.

```rust
#[test] fn a_done_decision_is_in_force_and_one_cited_after_its_close_does_not_make_the_citer_suspect() { /* D status done closed 2026-11-20; A status_since 2026-11-10 rests on [[d]] → assess(A) == Unanchored */ }
#[test] fn a_cited_decision_superseded_after_status_since_makes_the_citer_suspect_and_names_the_successor() { /* B log "2026-11-20 open -> superseded", body **Superseded by:** [[n]]; A status_since 2026-11-10 → Suspect([RestsOnEnded{key:b, how:SupersededBy(Some(n))}]) */ }
#[test] fn a_reconfirmed_status_since_after_the_supersession_clears_reason_2() { /* A status_since 2026-11-21 → not suspect for b */ }
#[test] fn a_non_decision_target_counts_by_its_closed_date() { /* bug file closed 2026-11-20 → RestsOnEnded{how: Closed(..)} */ }
#[test] fn an_anchor_change_and_a_gone_anchor_are_reasons_and_a_match_is_fresh() {}
#[test] fn suspicion_goes_one_level() { /* C rests on A rests on B, B anchor changed → A Suspect([RestsOnSuspect b]), C Unanchored */ }
#[test] fn an_ambiguous_and_a_missing_citation_are_reasons() {}
#[test] fn a_supersession_cycle_and_a_self_citation_terminate() { /* A Supersedes B, B Supersedes A; chain(A) has 2 keys; A rests on [[a]] → no RestsOnSuspect(a) loop, assess returns */ }
#[test] fn items_are_ordered_by_date_then_key_and_include_the_supersession() {}
#[test] fn in_force_at_counts_creation_and_leaving_force() { /* created 11-10, superseded 11-20: in at 11-15, out at 11-20 and 11-25 */ }
#[test] fn an_archived_decision_in_force_stays_in_force() { /* placement.archived = true, status done → in_force_at includes it; citer not suspect */ }
#[test] fn supersedes_target_live_names_a_target_still_in_force() {}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::timeline`
Expected: FAIL to compile.

- [ ] **Step 3: Implement the items listed under Produces**

Reason 2 compares `left_force_on(cited)` (a decision) or `cited.closed` (any other document) with `meta.status_since`, strictly later, as `cited_target_closed` does. Only forward labels count (`!is_backward`); `Superseded by` is forward but is never on an entry in force. Reason 3 assesses each cited decision with reason 3 turned off, so recursion depth is one and a cycle cannot loop.

- [ ] **Step 4: Run the tests to see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::timeline`
Expected: PASS (12 tests).

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/timeline/
git commit -m "feat(timeline): force, suspect reasons, chains, history items and in-force-at, pure" -- src/librarian/lifecycle/timeline/
```

### Task 5: The read verbs `decisions` and `timeline`, and the open-view line

**Files:**
- Create: `src/cli/boxes/timeline.rs` (argument parsing, text and JSON rendering)
- Modify: `src/cli/boxes/mod.rs` (dispatch beside `list|show|find`, and at the root), `src/cli/boxes/core.rs` (`CORE`, `CARD`), `src/cli/boxes/new.rs` (`RESERVED_KEYS` gains `decisions`, `timeline`), `src/cli/boxes/open.rs` (one line)
- Test: in-file unit tests of the renderers; e2e in `tests/cli_box.rs`

**Interfaces:**
- Consumes: Task 3 `load_for_box`, `load_all_decision_boxes`, `hash_in_worktree`; Task 4 `in_force`, `assess`, `items`, `in_force_at`, `chain`, `State`, `Reason`.
- Produces (used by Task 8):
  - `pub fn decisions(root: &Path, key: Option<&str>, args: &[String], json: bool) -> Result<Outcome>`
  - `pub fn timeline(root: &Path, key: Option<&str>, args: &[String], json: bool) -> Result<Outcome>`
  - `pub fn box_decision_counts(root: &Path, dir: &str) -> Option<(usize, usize)>` (in force, suspect; `None` when the box holds no decision)

Usage lines (copy into `CORE`):
- `codescout box [<key>] decisions [--at YYYY-MM-DD] [--json]`: "decisions in force, each fresh, suspect (with reasons) or unanchored; --at: in force on that date"
- `codescout box [<key>] timeline [--since YYYY-MM-DD] [--entry <entry>] [--json]`: "decision history, oldest first; --entry follows one chain across boxes"

Text shape (one decision per line, then the reasons indented):

```text
decisions: residuals (docs/trackers/streams/residuals): 4 in force, 1 suspect, 0 hidden (superseded or dropped)
- [[2026-11-21-a-linked-worktree-gates-once-at-integration-no-baseline-of]] open, unanchored: A linked worktree gates once…
- [[x]] done, suspect: …
    anchor src/cli/boxes/open.rs#open_box changed
```

- [ ] **Step 1: Write the failing tests**

```rust
// tests/cli_box.rs
#[test] fn decisions_lists_the_decisions_in_force_with_their_state() { /* temp repo: one fresh (anchor matches), one suspect (anchor edited after), one superseded; output has 2 lines, "suspect", "1 hidden" */ }
#[test] fn decisions_at_a_date_lists_what_was_in_force_then() {}
#[test] fn timeline_entry_follows_a_chain_across_two_boxes() {}
#[test] fn the_root_decisions_and_timeline_cover_every_box_and_an_archived_stream() {}
#[test] fn a_read_changes_no_file_and_two_runs_give_the_same_json() { /* snapshot every file's bytes before/after; compare stdout of 2 runs */ }
#[test] fn a_box_named_decisions_or_timeline_is_refused_by_box_new() {}
#[test] fn the_open_view_counts_decisions_only_in_a_box_that_holds_one() {}
#[test] fn decisions_and_timeline_refuse_a_bad_date_with_not_shown_and_exit_2() {}
```

The card test (`CARD` at most 800 bytes) must stay green; if the two lines do not fit, the card names them on one line `decisions timeline (codescout box help decisions)` and `help` prints the full usage (spec "Left to the builder").

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --test cli_box decisions timeline`
Expected: FAIL (unknown verb).

- [ ] **Step 3: Implement `decisions`, `timeline` and `box_decision_counts` in `src/cli/boxes/timeline.rs`, and wire the dispatch, `CORE`, `RESERVED_KEYS` and the open-view line `decisions: N in force, M suspect (codescout box <key> decisions)`**

Each run writes its `call:box` usage row like the other core reads (the existing dispatch does it; check the new verbs reach it).

- [ ] **Step 4: Run the tests to see them pass**

Run: `scripts/with-slot.sh cargo test --test cli_box` and `scripts/with-slot.sh cargo test --lib cli::boxes`
Expected: PASS, no existing test fails.

- [ ] **Step 5: Commit**

```bash
git add src/cli/boxes/timeline.rs src/cli/boxes/mod.rs src/cli/boxes/core.rs src/cli/boxes/new.rs src/cli/boxes/open.rs tests/cli_box.rs
git commit -m "feat(box): core read verbs decisions and timeline, per box and at the root; the open view counts decisions" -- src/cli/boxes/timeline.rs src/cli/boxes/mod.rs src/cli/boxes/core.rs src/cli/boxes/new.rs src/cli/boxes/open.rs tests/cli_box.rs
```

### Task 6: The anchor door (needs part 2 merged)

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`DocDoor` trait: one method with a default)
- Modify: `src/cli/boxes/door.rs` (`LibrarianDoor` implements it), the test `FakeDoor` in `src/cli/boxes/write.rs`
- Create: `src/librarian/tools/lifecycle_anchors.rs` (the in-crate writer), `src/librarian/lifecycle/anchor.rs` gains `prepare`
- Modify: `src/memory/anchors.rs` (`machine_local` becomes `pub(crate)`)
- Test: in-file tests of each

**Interfaces:**
- Consumes: Task 1, Task 2 `set_anchors`; `crate::librarian::read_door::ReadDoor::text_for_write`; `crate::librarian::util::write_catalogued_file(roots, full, content)`; `super::places_as_entry(ctx, full)`; `super::managed_roots(ctx)`.
- Produces:
  - `DocDoor::set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value>` with a default body that returns a `RecoverableError` "anchors are written by `codescout box` only". `AdapterDoor` (the MCP memory route) keeps the default.
  - `pub fn prepare(root: &Path, targets: &[String]) -> Result<Vec<Anchor>, PrepareError>` in `anchor.rs`: for each target, refuse when the path is outside `root`, named by `.gitignore` (`machine_local`), not tracked, or different from `HEAD` (`git diff --quiet HEAD -- <path>` exits 1, or it is staged); then `hash_text(target_text(<file text>, target))`. `PrepareError` wraps `AnchorError` and the four refusals, each naming the target.
  - `pub async fn write_anchors(ctx: &ToolContext, id: &str, anchors: &[Anchor]) -> Result<Value>` in `lifecycle_anchors.rs`: the row by id, `places_as_entry` or refuse, the entry's `entry_kind` must be `decision` or refuse, `set_anchors`, `write_catalogued_file`, then the row's `updated_at` and `file_mtime` as `update::call` sets them (`update.rs:897-915`). Returns `{"id", "rel_path", "anchors": <count>}`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn prepare_refuses_a_dirty_an_untracked_an_ignored_and_an_outside_path() {}
#[test] fn prepare_hashes_a_committed_symbol() {}
#[tokio::test] async fn write_anchors_sets_the_list_on_a_decision_and_refuses_another_kind() {}
#[tokio::test] async fn the_memory_route_door_refuses_set_anchors() {}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::anchor librarian::tools::lifecycle_anchors memory::intent::boxes`
Expected: FAIL to compile.

- [ ] **Step 3: Implement the items listed under Produces**

The write verb holds the project write lock across the whole run (part 2 rule in `door.rs`); `write_anchors` takes no lock of its own.

- [ ] **Step 4: Run the tests to see them pass**

Run: same command. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/memory/intent/boxes.rs src/cli/boxes/door.rs src/cli/boxes/write.rs src/librarian/tools/lifecycle_anchors.rs src/librarian/tools/mod.rs src/librarian/lifecycle/anchor.rs src/memory/anchors.rs
git commit -m "feat(timeline): DocDoor::set_anchors, written in-crate from targets the binary hashes at HEAD" -- src/memory/intent/boxes.rs src/cli/boxes/door.rs src/cli/boxes/write.rs src/librarian/tools/lifecycle_anchors.rs src/librarian/tools/mod.rs src/librarian/lifecycle/anchor.rs src/memory/anchors.rs
```

### Task 7: The write verbs `supersede`, `reaffirm` and `add --anchor` (needs part 2 merged)

**Files:**
- Create: `src/memory/intent/decisions.rs` (box functions; `boxes.rs` is over 2300 lines)
- Modify: `src/memory/intent/mod.rs`, `src/cli/boxes/write.rs` (argument parsing, the multi-file commit line), `src/cli/boxes/mod.rs` (dispatch beside `add|now|edit|close`), `src/cli/boxes/core.rs` (`CORE`)
- Test: in-file tests over `FakeDoor`; e2e in `tests/cli_box.rs`

**Interfaces:**
- Consumes: part 2 `file_entry(door, box_key, &NewBoxEntry) -> Result<Value>` (returns `{"id","abs_path","key","collection"}`), `box_close_with(door, box_key, subject, status, content)`; Task 3 `load_for_box`, `KeyIndex`; Task 4 `in_force`; Task 6 `prepare`, `DocDoor::set_anchors`.
- Produces:
  - `pub(crate) async fn box_supersede(door: &dyn DocDoor, box_key: &str, olds: &[&str], entry: &NewBoxEntry<'_>, anchors: &[Anchor]) -> Result<Value>`: returns `{"key", "rel_path", "closed": [{"key","rel_path","collection"}]}`.
  - `pub(crate) async fn box_reaffirm(door: &dyn DocDoor, box_key: &str, subject: &str, anchors: Option<&[Anchor]>, reason: Option<&str>) -> Result<Value>`.
  - CLI usage lines:
    - `codescout box <key> supersede <old>... [--title T] [--text body -] [--anchor TARGET]... [JSON]`: "file a decision that replaces each <old> (any box) and close each as superseded; commits nothing and prints the git commit line"
    - `codescout box <key> reaffirm <entry> [--anchor TARGET]... [--text reason -]`: "record that the decision still holds: re-confirm its status and re-hash its anchors; commits nothing and prints the git commit line"
    - `add` gains `[--anchor TARGET]...`, accepted only with kind `decision`.

Order inside `box_supersede` (spec D2): resolve every `<old>` through the key index (exactly one file, kind `decision`, in force, its box declares `superseded: terminal`), check box `key` declares `decision` and `superseded: terminal`, and run `prepare` on the anchors, all before any write; then `file_entry` with body `**Supersedes:** [[<old>]]` lines first; then `set_anchors` when there are anchors; then for each old `box_close_with(door, <old's collection>, <old key>, "superseded", Some("**Superseded by:** [[<new>]]\n"))`. A refusal of `box_close_with` after the create returns an error that names the new key and the command `codescout box <old box> close <old> superseded` (the half-done state D2 describes).

`box_reaffirm`: refuse a decision not in force; `prepare` the given anchors, or re-`prepare` the stored targets when none are given; `set_anchors`; then `doc(update)` with the same status; a reason adds a dated paragraph under `## Reaffirmed` in the same update: `body_edits` with heading `## Reaffirmed` and action `insert_after` when the section exists; otherwise the section is added at the end of the body (the `body_edits` actions are `replace`, `insert_before`, `insert_after`, `remove` and `edit`; read how `box_close_with` adds `## Closed` and do the same). When the status update changes no frontmatter (same day, same actor: `apply_status` skips an equal item) and the anchors changed, the run succeeds (Review Focus 1).

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test] async fn supersede_across_two_boxes_writes_the_line_closes_the_old_and_commits_nothing() { /* old status superseded, ## Closed has **Superseded by:** [[new]], log item; printed commit line names both files */ }
#[tokio::test] async fn supersede_within_one_box_and_of_a_decision_in_an_archived_stream() {}
#[tokio::test] async fn supersede_refuses_with_nothing_written() {
    // for each: ambiguous key; not a decision; already superseded; box without superseded: terminal (refusal names the readme line); anchor file dirty
    // assert: no new file in either box, old file bytes unchanged
}
#[tokio::test] async fn supersede_takes_two_olds_and_closes_both() {}
#[tokio::test] async fn a_close_that_fails_after_the_create_names_the_new_key_and_the_repair_command() {}
#[tokio::test] async fn reaffirm_rehashes_reconfirms_and_clears_reason_1_and_2() {}
#[tokio::test] async fn reaffirm_twice_on_one_day_succeeds() {}
#[tokio::test] async fn reaffirm_refuses_a_superseded_decision() {}
#[tokio::test] async fn add_with_anchor_is_refused_for_a_kind_other_than_decision() {}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib memory::intent::decisions` and `scripts/with-slot.sh cargo test --test cli_box supersede reaffirm`
Expected: FAIL.

- [ ] **Step 3: Implement the items listed under Produces and wire the dispatch and `CORE`**

The commit line: generalise part 2's `commit_line(key, verb, entry, rel)` to a list of paths (`git add -- <p>... && git commit -m "…" -- <p>...`, every word quoted as part 2 does).

- [ ] **Step 4: Run the tests to see them pass**

Run: same commands, plus `scripts/with-slot.sh cargo test --lib cli::boxes`. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/memory/intent/decisions.rs src/memory/intent/mod.rs src/cli/boxes/write.rs src/cli/boxes/mod.rs src/cli/boxes/core.rs tests/cli_box.rs
git commit -m "feat(box): core write verbs supersede and reaffirm, and add --anchor for decisions" -- src/memory/intent/decisions.rs src/memory/intent/mod.rs src/cli/boxes/write.rs src/cli/boxes/mod.rs src/cli/boxes/core.rs tests/cli_box.rs
```

### Task 8: `check` findings and the hot-view flag

**Files:**
- Modify: `src/cli/boxes/check.rs` (`Findings`, `findings`, `render_text`, scope line at L78)
- Modify: `src/librarian/lifecycle/hot_view.rs` (`hot_view` signature, `HotEntry`, `HotReason`, `render_markdown`) and every caller of `hot_view` (find them with `references`)
- Test: in-file tests of both; `tests/cli_box.rs`

**Interfaces:**
- Consumes: Task 3 `load_for_box`; Task 4 `assess`, `supersedes_target_live`, `in_force`; Task 3's measured cost and its rule.
- Produces:
  - `Findings.supersedes_target_live: Vec<String>` and `Findings.suspect: Vec<String>` (one rendered line each, JSON arrays of strings); `is_empty` covers them.
  - Scope line: `check: {key} ({dir}). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders.`
  - `pub fn hot_view(loaded: &LoadedCollection, today: NaiveDate, suspect: &BTreeMap<Key, String>) -> Result<HotView, ArchivedCollection>`; `HotEntry.suspect: Option<String>` (the first reason); `HotReason::Suspect` for a decision in force whose status is not live (a `done` decision); a flagged entry counts in `hidden_flagged` like `stale`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_suspect_decision_is_a_finding_of_its_own_box_only() { /* A in box l suspect via [[b]] in box s; check l exits 1 with the line; check s exits 0 */ }
#[test] fn a_hand_written_supersedes_line_on_a_live_target_is_a_finding_that_names_the_command() {}
#[test] fn a_suspect_open_decision_is_flagged_and_a_suspect_done_decision_becomes_hot() {}
#[test] fn the_hot_view_keeps_a_suspect_entry_under_the_cap() {}
```

- [ ] **Step 2: Run them to see them fail**

Run: `scripts/with-slot.sh cargo test --lib cli::boxes::check lifecycle::hot_view`
Expected: FAIL.

- [ ] **Step 3: Implement**

The hot-view caller builds `suspect` with `load_for_box` for the collection it shows, or, when Task 3's measurement exceeded 300 ms, with a `DocSet` of the collection's own folder only; then its `SCOPE` text says `suspect: this collection's citations only`.

- [ ] **Step 4: Run the tests to see them pass**

Run: same command, plus `scripts/with-slot.sh cargo test --test cli_box`. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/cli/boxes/check.rs src/librarian/lifecycle/hot_view.rs <each hot_view caller> tests/cli_box.rs
git commit -m "feat(box): check reports suspect decisions and live supersede targets; the hot view flags suspect decisions" -- src/cli/boxes/check.rs src/librarian/lifecycle/hot_view.rs <each hot_view caller> tests/cli_box.rs
```

### Task 9: Readmes, templates, guides, and the gate

**Files:**
- Modify (through the door, `codescout doc update <id> --body -` or `body_edits`): readmes of `horizon`, `residuals`, `context-migration` (status `superseded: terminal`; `decision` in the kinds where absent; horizon § Relations names `codescout box <key> supersede`)
- Modify: the built-in templates under `src/cli/boxes/templates/` and `.codescout/templates/` that a decision box would use (teach `supersede`, `reaffirm`, `decisions`, `timeline`)
- Modify: `.codescout/harness.md` § The core verbs (the core is no longer five verbs; list them from `CORE`)
- Modify: `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` § D2 (one sentence: an entry of kind `decision` may also end as `superseded`)
- Test: `codescout box residuals check`, `codescout box horizon decisions`, the full gate

- [ ] **Step 1: Write a failing e2e test** `the_decision_boxes_of_this_repository_declare_superseded` in `tests/cli_box.rs`, reading the three readmes of the repository and asserting `superseded: terminal`.

- [ ] **Step 2: Run it to see it fail**

Run: `scripts/with-slot.sh cargo test --test cli_box the_decision_boxes_of_this_repository_declare_superseded`
Expected: FAIL.

- [ ] **Step 3: Edit the readmes, templates, `harness.md` and lifetimes D2 as listed**

- [ ] **Step 4: Run the test, the live commands and the gate**

Run: the test above. Expected: PASS.
Run: `codescout box horizon decisions` and `codescout box decisions`. Expected: the 7 existing decisions, all in force, all unanchored.
Run (main checkout, untouched tree; long, so background it and wait for the wake): `./scripts/gate.sh`. Expected: FMT, CLIPPY, LEAN, DEFAULT and Python lanes exit 0.

- [ ] **Step 5: Commit**

```bash
git add docs/boxes/knowledge/horizon/readme.md docs/boxes/runtime/residuals/readme.md docs/boxes/runtime/context-migration/readme.md src/cli/boxes/templates/ .codescout/templates/ .codescout/harness.md docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md tests/cli_box.rs
git commit -m "docs(box): decision boxes declare superseded, templates and the harness teach the timeline verbs, lifetimes D2 amended" -- docs/boxes/knowledge/horizon/readme.md docs/boxes/runtime/residuals/readme.md docs/boxes/runtime/context-migration/readme.md src/cli/boxes/templates/ .codescout/templates/ .codescout/harness.md docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md tests/cli_box.rs
```

After the gate: anchor the existing decisions where it makes sense (spec build step 10) and note in the session log the date to read the suspect rate, two weeks later.
