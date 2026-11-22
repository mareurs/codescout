---
id: e0c65fcdcbc9362c
kind: plan
status: draft
title: 'Bugs box, phase 1: the built-in issues template, the D2 fix-anchor check for box entries, duplicate search over the box: implementation plan'
---

# Bugs box, phase 1: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the built-in `issues` box template, make the fix-anchor check cover box entries (D2), and make two scripts find open bugs in the box, all without a box existing yet.

**Architecture:** The template is one more file in `src/cli/boxes/templates/` that `builtin()` loads. D2 widens one predicate in `src/librarian/tools/doctor.rs` (`kind == "bug"` becomes "a `kind: bug` file, or a `kind: entry` file whose frontmatter says `entry_kind: bug`") and adds one parameter to `closing_advisory` so its pointer can name the box. The scripts read the box folder by path, because the catalog has no `entry_kind` column.

**Tech Stack:** Rust (codescout crate, `cargo test`), Python 3 (box scripts, pytest).

**Spec:** `docs/superpowers/specs/2026-11-22-bugs-box-design.md` (id `6c547e9e22911ae2`). Phase 2 (this repository's box, the text that names it) is a separate plan, written after box core part 2 merges.

## Global Constraints

- Template name `issues`; the box key in this repository is `bugs`; the box path is `docs/trackers/ledgers/bugs/` (`box new` fixes the path).
- Statuses: `open`, `taken`, `investigating`, `zombie` are class `open`; `fixed`, `mitigated`, `wontfix`, `superseded` are class `terminal`. `initial_status: open`. No `deferred` status, because it needs `revisit_by`.
- Fields: `severity` (enum `low`, `medium`, `high`), `claimed_by`, `unverified`, `no_fix_commit`, `last_observed` (scalars), `related` (list). `commit: new-entries`, `key_style: dated`, `hot_cap: 12`, `stale_after: 30d` (as `frictions`).
- No `Class fit` section and no `cluster/` tag anywhere in the template.
- The readme body is at most 2,000 bytes (the box core part 2 limit, reported by the builder check and not yet read from its branch).
- The readme body names the four fix-anchor grammar tokens literally: `## Fix provenance`, `- **SHA:**`, `- **patch-id:**`, `no_fix_commit`.
- The `## Entry template` section of a readme ends at the next line that starts with `## ` outside a code fence (`entry_template`, `src/librarian/lifecycle/write.rs:116`). The skeleton therefore uses bold labels, not `## ` headings.
- A guide served to every repository does not name the key `bugs`.
- Agent-facing text states the current situation only: no "was removed", no "formerly" (`CLAUDE.md`, Prompt Surface Consistency).
- Commit each task by pathspec (`git commit -m ... -- <paths>`): the index is shared. Run `./scripts/gate.sh` once, in Task 4.

## Recon notes (2026-11-22; each read this session)

- `closing_advisory(kind, new_status, content)` and `refuse_unanchored_archive(kind, status, content, surface)` are in `src/librarian/tools/doctor.rs:7622` and `:7666`. Production callers: `update.rs:869` and `:879` (`row.kind`, `new_content`), `mv.rs:366` (`row.kind`, `content_before`). The catalog row (`ArtifactRow`, `catalog/artifact.rs`) has `kind` and `abs_path`, and no `rel_path` and no `entry_kind`.
- A box entry has catalog kind `entry` (checked: `codescout doc find --kind entry` returns 50 rows, all `entry`). A box close goes through `doc(update, patch={body}, status=...)` in the part 2 design (`docs/superpowers/plans/2026-11-19-memory-intent-core-step-1.md`), so `update.rs` sees it. Whether the part 2 core `close` takes the same route is not checked; phase 2 verifies it.
- `refuse_unanchored_archive` does not use `CLOSING_SECTION`. Only `closing_advisory` does, so only it needs a path.
- `entry_kind` is in `Frontmatter.extra` (`lifecycle/entry.rs:83`, `present`).
- Deviations from the spec, each forced by what the code does:
  1. The skeleton uses bold labels (`**Summary:**` ...), not headings, because of the `## ` rule above. The fix-anchor section is still a `## Fix provenance` heading that the writer adds at close.
  2. The banner on `docs/issues/_TEMPLATE.md` moves to phase 2. Before the box exists it would name a box that does not exist.
  3. The built-in readme does not link to `docs/conventions/bug-file-reference.md`: other repositories do not have it. Phase 2 creates the file and adds the pointer to this repository's own box readme.

## Review Focus

- A box entry with `entry_kind: bug` closed as `wontfix` or `superseded` gets no advisory and no refusal (Task 2).
- A `kind: entry` file with no frontmatter, or with `entry_kind: Bug` (capital) or `bug ` (trailing space), is not a bug record, and nothing panics (Task 2).
- A box entry moved into `<box>/archive/` without the pair is refused, and with `no_fix_commit` it passes (Task 2).
- A legacy bug and a box bug that share words are both offered as duplicate candidates, and a terminal or archived box bug is not (Task 3).
- A `zombie` entry needs no `revisit_by`, and an entry file with `zombie` status passes the box check (Task 1).

---

### Task 1: The built-in `issues` template

**Files:**
- Create: `src/cli/boxes/templates/issues.md`
- Modify: `src/cli/boxes/templates.rs` (`builtin()` at line 183, and the tests module from line 312)

**Interfaces:**
- Consumes: `parse(name: &str, text: &str, origin: Origin) -> Result<Template, String>`, `Template { name, lifetime, singleton, summary, extra, body, origin }`, `Lifetime::Ledger`, `crate::librarian::lifecycle::write::entry_template(readme_body: &str) -> Option<String>`, `door_input(t: &Template, a: &NewArgs) -> Result<(String, Value), String>` (`src/cli/boxes/new.rs:225`).
- Produces: `builtin()` returns `[issues, worklog]` in that order. The `issues` template has `lifetime: ledger`, `singleton: false`. Task 2 reads `src/cli/boxes/templates/issues.md` with `include_str!`.

- [ ] **Step 1: Write the failing tests** in the tests module of `src/cli/boxes/templates.rs`. Replace `the_builtin_set_is_worklog_and_it_parses` with `the_builtin_set_is_issues_and_worklog_and_each_parses`; add the others.

```rust
// names of builtin() == ["issues", "worklog"]
// issues: (lifetime, singleton, origin) == (Lifetime::Ledger, false, Origin::Builtin);
//         extra has "statuses" and "fields"; extra has no "exit_when", "lifetime", "summary";
//         body starts with "# {title}"; worklog assertions of the old test stay.
fn the_issues_statuses_are_four_open_and_four_terminal()
//   extra["statuses"] == json!({"open":"open","taken":"open","investigating":"open","zombie":"open",
//                               "fixed":"terminal","mitigated":"terminal","wontfix":"terminal","superseded":"terminal"})
fn the_issues_entry_template_is_read_by_the_lifecycle_reader_and_has_no_class_fit()
//   let t = entry_template(&issues.body).unwrap();
//   t.starts_with("**Summary:**"); t contains "**Symptom:**", "**Reproduction:**", "**Root cause:**",
//   "**Evidence:**", "**Fix:**", "**Tests added:**", "**Resume:**"; !t.contains("Class fit")
fn the_issues_readme_body_is_at_most_2000_bytes()   // issues.body.len() <= 2000
fn the_issues_fields_are_the_six_of_the_spec()
//   extra["fields"] keys == {severity, claimed_by, unverified, no_fix_commit, last_observed, related};
//   fields["severity"]["values"] == ["low","medium","high"]
fn door_input_of_issues_makes_the_bugs_box_path()
//   door_input(&issues, &NewArgs{key:Some("bugs"), title:"Bugs", owner:None, exit_when:None})
//   -> key "bugs", rel_path "docs/trackers/ledgers/bugs/readme.md", extra["template"] == "issues"
```

- [ ] **Step 2: Run them and see them fail.**
  Run: `scripts/with-slot.sh cargo test --lib cli::boxes::templates`
  Expected: FAIL (the set is `["worklog"]`, `issues.md` does not exist). Confirm the module path on the first run.

- [ ] **Step 3: Create `src/cli/boxes/templates/issues.md`** and **add it to `builtin()`** (`include_str!("templates/issues.md")`, `.expect("the built-in issues template parses")`, return `vec![issues, worklog]`).

Frontmatter, exact (the summary has no colon, which YAML would break on; if `type: list` needs another spelling, the parse test says so):

```yaml
---
lifetime: ledger
singleton: false
summary: bugs of a repository, from open to fixed, each fix with its anchor
entry_kinds:
- bug
statuses:
  open: open
  taken: open
  investigating: open
  zombie: open
  fixed: terminal
  mitigated: terminal
  wontfix: terminal
  superseded: terminal
initial_status: open
key_style: dated
fields:
  severity: {type: enum, values: [low, medium, high]}
  claimed_by: {type: scalar}
  unverified: {type: scalar}
  no_fix_commit: {type: scalar}
  last_observed: {type: scalar}
  related: {type: list}
commit: new-entries
hot_cap: 12
stale_after: 30d
---
```

The body is `# {title}` and then these parts, each short, with `## Entry template` last: when to open a bug (list); the statuses, one line each; how to add (`codescout box <key> add`, blank body so the skeleton applies); how an entry ends (the four grammar tokens, `no_fix_commit` for a fix with no commit, and the first-word discharge of `unverified:`); `## Entry template` holding the eight bold labels in this order: `Summary`, `Symptom`, `Reproduction`, `Root cause` (its hint says to add one line for what measured it), `Evidence`, `Fix`, `Tests added`, `Resume`. Copy the substance from the comment block of `docs/issues/_TEMPLATE.md` (lines 13-164), without the `Class fit` and `cluster/` steps. Measure the body: `wc -c` of the part after the second `---`.

- [ ] **Step 4: Run the tests and see them pass.**
  Run: `scripts/with-slot.sh cargo test --lib cli::boxes`
  Expected: PASS, including every old `worklog` test.

- [ ] **Step 5: Prove the template makes a readable box.** Find the existing test that runs `box new worklog` end to end (`grep -rn "box new\|\"new\"" tests/`) and add its sibling for `issues`: in a tempdir repository, `box new issues bugs --title "Bugs"` exits 0; then `codescout box bugs`, `list` and `check` exit 0, and an entry with `status: zombie` and no `revisit_by` raises no finding. If no such end-to-end test exists, write this one by hand in a tempdir with `git init`.

- [ ] **Step 6: Commit.**
  `git commit -m "feat(box): the built-in issues template: a ledger of bugs with eight statuses, no class fit, a short readme and a bold-label skeleton" -- src/cli/boxes/templates/issues.md src/cli/boxes/templates.rs <the new test file>`

---

### Task 2: D2, the fix-anchor check covers box entries

**Files:**
- Modify: `src/librarian/tools/doctor.rs` (`closing_advisory` 7622, `refuse_unanchored_archive` 7666, the tests near 24930-24982)
- Modify: `src/librarian/tools/update.rs:879` (pass the path)
- Modify: `src/prompts/mod.rs` (add one test beside `bug_template_states_the_fix_anchor_grammar_doctor_enforces`, line 2968)

**Interfaces:**
- Consumes: `fix_anchor_gap`, `declares_fix_pair`, `fix_anchor_remedy` (unchanged); `crate::librarian::frontmatter::parse(&str) -> Result<(Option<Frontmatter>, String), _>`; `crate::librarian::lifecycle::layout::place(rel_path: &str)`; `in_archive_dir(&Path) -> bool`.
- Produces:
  - `pub(crate) fn is_bug_record(kind: &str, content: &str) -> bool`: true for `kind == "bug"`; true for `kind == "entry"` when the frontmatter has `entry_kind` equal to the string `bug` (exact match); false otherwise, including unparseable or absent frontmatter.
  - `pub(crate) fn closing_advisory(kind: &str, abs_path: &Path, new_status: &str, content: &str) -> Option<String>`: same behavior as today for a `kind: bug` file. For a box entry the closing sentence ends `See the readme of its box (codescout box <key>).`, with `<key>` the collection key read from `abs_path` (the part from `docs/trackers/` on, through `place()`), or the literal `<key>` when the path is not in a box.
  - `refuse_unanchored_archive` keeps its signature; only its first condition changes.

- [ ] **Step 1: Write the failing tests** in `doctor.rs`. First update the six existing `closing_advisory(...)` calls to the new signature with `Path::new("docs/issues/2026-11-22-x.md")` as the second argument; they must still pass in Step 4. Then add:

```rust
const BOX_ENTRY_PATH: &str = "/r/docs/trackers/ledgers/bugs/2026-11-22-x.md";
fn box_entry(entry_kind: &str, status: &str, extra: &str) -> String {
    format!("---\nkind: entry\nentry_kind: {entry_kind}\nstatus: {status}\n{extra}---\n\nBody.\n")
}
fn a_box_entry_closed_fixed_without_the_pair_gets_the_advisory()
//   closing_advisory("entry", Path::new(BOX_ENTRY_PATH), "fixed", &box_entry("bug","fixed","")) is Some;
//   contains "no fix anchor", "## Fix provenance", "no_fix_commit", "codescout box bugs";
//   !contains "docs/issues/_TEMPLATE.md"
fn the_advisory_names_a_key_placeholder_when_the_path_is_in_no_box()
//   path "/r/docs/other/x.md" -> contains "codescout box <key>"
fn a_box_entry_of_another_kind_or_status_gets_no_advisory_and_no_refusal()
//   entry_kind friction (any status); entry_kind bug with status wontfix, superseded, open:
//   closing_advisory is None and refuse_unanchored_archive("entry", status, content, "move") is Ok
fn is_bug_record_is_exact_and_total()
//   true: ("bug", anything), ("entry", box_entry("bug",..));
//   false: ("tracker", box_entry("bug",..)), ("entry", box_entry("Bug",..)), ("entry", box_entry("bug ",..)),
//          ("entry", "no frontmatter at all"), ("entry", "---\nkind: entry\n---\n")   // none panics
fn a_box_entry_archive_is_refused_without_the_pair_and_passes_with_it()
//   refuse_unanchored_archive("entry","fixed", no_pair,"move") is Err and its text contains "no fix anchor";
//   with a SHA only -> Err containing "patch-id"; with the pair -> Ok; with no_fix_commit: "x" in frontmatter -> Ok
fn the_archive_folder_of_a_box_is_an_archive_dir()
//   in_archive_dir(Path::new("/r/docs/trackers/ledgers/bugs/archive/x.md")) is true
```

In `src/prompts/mod.rs` add `box_template_issues_states_the_fix_anchor_grammar_doctor_enforces`: it reads `include_str!("../cli/boxes/templates/issues.md")` and asserts the four tokens, with the same failure text as the existing test but naming the template file.

- [ ] **Step 2: Run them and see them fail.**
  Run: `scripts/with-slot.sh cargo test --lib librarian::tools::doctor::tests::closing_advisory` and `... prompts::tests::box_template`
  Expected: FAIL to compile (signature), then FAIL on the new assertions.

- [ ] **Step 3: Implement.** Add `is_bug_record` next to `closing_advisory`. In `closing_advisory` and `refuse_unanchored_archive`, replace `kind != "bug"` with `!is_bug_record(kind, content)`. In `closing_advisory`, build the closing pointer from the kind: `CLOSING_SECTION` when `kind == "bug"`, the box pointer otherwise. Put the key lookup in one private helper `fn box_key_of(abs_path: &Path) -> Option<String>`. Update the one production caller `update.rs:879` to pass `&row.abs_path`. `mv.rs:366` needs no change.

- [ ] **Step 4: Run the tests and see them pass.**
  Run: `scripts/with-slot.sh cargo test --lib librarian::tools` and `scripts/with-slot.sh cargo test --lib prompts`
  Expected: PASS, including `closing_advisory_points_at_a_file_that_states_the_fix_anchor_shape` and `bug_template_states_the_fix_anchor_grammar_doctor_enforces`, unchanged.

- [ ] **Step 5: Mutation check.** Run `./scripts/mutation-probe.sh` over `is_bug_record` (see `docs/PROBES.md` for the invocation). Mutations to expect killed: `kind == "entry"` removed, the `entry_kind` comparison turned into `contains`, the result forced `true`. A survivor means a missing test: add it.

- [ ] **Step 6: Commit.**
  `git commit -m "feat(librarian): the fix-anchor advisory and the archive guard cover a box entry whose entry_kind is bug" -- src/librarian/tools/doctor.rs src/librarian/tools/update.rs src/prompts/mod.rs`

---

### Task 3: Duplicate search over the box

**Files:**
- Modify: `.codescout/scripts/frictions/note.py` (`candidates`, line 297)
- Modify: `.codescout/scripts/albert-feedback/file.py` (`candidates`, line 158)
- Test: `tests/test_box_frictions_note.py`, `tests/test_box_albert_feedback_file.py`

**Interfaces:**
- Consumes: `codescout.doc.find_iter(**filters)`; the module constants `OPEN_BUG_STATUSES = ["open", "taken", "investigating"]` and `NOT_ENTRIES = {"readme.md"}`; the fake `Doc.find_iter` in each test file.
- Produces: in each script, a constant `BUGS_BOX_DIR = "docs/trackers/ledgers/bugs/"` and a function `open_box_bugs()` returning the rows of that folder whose `status` is in `OPEN_BUG_STATUSES` and whose file name is not in `NOT_ENTRIES`. `candidates()` offers legacy bugs, box bugs and frictions together, capped as before.

The lookup is by `rel_path` and the status is filtered in Python, because the catalog has no `entry_kind` column and a combined `rel_path` plus `status` filter is not checked.

- [ ] **Step 1: Write the failing tests.** In each test file extend the fake `Doc.find_iter` with a `bugs_box_rows` list returned when `"docs/trackers/ledgers/bugs/"` is in `json.dumps(filters)`. Add `test_candidates_include_open_box_bugs` (a legacy bug and a box bug share words with the title; both appear in the output; the box one is cited by its path), `test_candidates_leave_out_terminal_box_bugs_and_the_box_readme` (a `fixed` box row and a `readme.md` row do not appear), and a cap test (four matching rows from the three sources give at most `MAX_CANDIDATES`).

- [ ] **Step 2: Run them and see them fail.**
  Run: `python3 -m pytest tests/test_box_frictions_note.py tests/test_box_albert_feedback_file.py -q` (use the runner of the gate's Python lane if it differs: `./scripts/gate.sh`, first step).
  Expected: FAIL on the new tests only.

- [ ] **Step 3: Implement** `BUGS_BOX_DIR` and `open_box_bugs()` in both scripts, and add its rows to the `list(bugs) + ...` sequences in `candidates()`. The scripts read through `codescout.doc.find_iter` only (`tests/test_box_verbs_write_only_through_the_door.py` stays green).

- [ ] **Step 4: Run the tests and see them pass.**
  Run: `python3 -m pytest tests/test_box_frictions_note.py tests/test_box_albert_feedback_file.py tests/test_box_verbs_write_only_through_the_door.py -q`
  Expected: PASS.

- [ ] **Step 5: Commit.**
  `git commit -m "feat(box): the frictions and albert-feedback verbs offer open bugs of the bugs box as duplicate candidates" -- .codescout/scripts/frictions/note.py .codescout/scripts/albert-feedback/file.py tests/test_box_frictions_note.py tests/test_box_albert_feedback_file.py`

---

### Task 4: Integration

**Files:** none new.

- [ ] **Step 1: Run the gate once.** `./scripts/gate.sh` (in a linked worktree: this is the one full run; per-task runs used targeted tests). Expected: every step green. A red step is a finding: fix it in the owning task, or file it with `codescout box frictions note` when it is a tool friction.
- [ ] **Step 2: Check the key gate and the budgets.** `codescout key-gate` exits 0; `claude_md_stays_within_its_byte_budget` is green (no `CLAUDE.md` change in phase 1).
- [ ] **Step 3: Report.** State what ran and what passed. Phase 2 is the next plan: it starts when box core part 2 has merged.

## Self-review

- **Spec coverage:** template (Task 1); D2 closing-time checks and the grammar-token test (Task 2); duplicate scripts (Task 3); order and gate (Task 4). Phase 2 items (box in this repository, the banner, `bug-file-reference.md`, `CLAUDE.md`, system prompt, `TAXONOMY.md`, bootstrap guide, follow-ups in `residuals`, the check that the part 2 `close` reaches `update.rs`) are outside this plan. The three deviations are listed in the recon notes.
- **Type consistency:** `is_bug_record(kind: &str, content: &str) -> bool` and `closing_advisory(kind, abs_path: &Path, new_status, content)` are used the same way in Task 2's tests and implementation. `builtin()` order `[issues, worklog]` matches Task 1's test.
- **Proportion:** no step carries a function body; the one algorithm left to the implementer is the key lookup from a path.
