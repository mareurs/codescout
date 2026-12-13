---
anchors:
- src/tools/edit_file/mod.rs#perform_edit sha256:d92740bd56c7348725a486b92fed025b8fc8b5b9cf1f3eb215358201a49cc288
- src/tools/symbol/edit_code.rs#finish_replace_response sha256:19fa37e127819ddc6427ddaa75753be0381a7a7e1346de490a8d2905d2d1e08e
- src/tools/markdown/edit_markdown.rs#edit sha256:4b05e364472c3be71d83ff0cbc6e447496dc06600d5e5ae0a05d80ea9280fd64
---

# Write answer: `lines` and `checked` (CAP-18) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The answers of `create_file`, `edit_file` and `edit_code` (`replace`, `insert`, `remove`) name the lines the write changed, in the file after the write, and the checks that ran and passed.

**Architecture:** One module, `src/tools/write_report.rs`, computes post-write line ranges from a line diff of the file before and after the write (`git2::Patch::from_buffers`, `git2` is already a dependency) and writes `lines` and `checked` onto an answer. Each tool calls it at the point where its write and its checks ran, so `checked` never claims a check that did not run. One guide section, delivered on the first write call of a session, says what the two fields mean.

**Tech Stack:** Rust, `git2 0.20` (vendored libgit2), `serde_json`, tokio tests with `MockLspProvider`.

**Spec:** `docs/superpowers/specs/2026-12-13-write-answer-lines-and-checked-design.md`

## Global Constraints

- `lines` is always a JSON array of strings `"a-b"`, 1-based and inclusive, in the file AFTER the write. One form for every tool; a single line is `"42-42"`.
- At most 10 ranges; when there are more, the array holds the first 10 and then one string `"+N more"`.
- `checked` is always a JSON array, a subset of `["syntax", "symbols"]` in that order. It lists a check only on a code path where that check ran for the file's language and passed. A path that skipped part of the check (Python's indentation scan) does not list `syntax`. A check that ran and ended in a `warning` is not listed.
- No written text is echoed (ADR `2026-11-23-a-write-response-names-the-path-it-wrote`).
- A held write (an answer with `pending_ack`) gets neither field.
- `replaced_lines`, `inserted_at_line`, `removed_lines` and `line_count` keep their names and meaning: `replaced_lines` names the OLD range of the replaced symbol. `lines` is the new, post-write fact. The `claude-plugins` fixtures quote `replaced_lines` and stay valid.
- Out of scope: `memory`, `box`, `doc`, `edit_code rename`, `register_library`, `onboarding`.
- Agent-facing prompt text states the current behaviour only, no history (`src/prompts/README.md`).
- Commit by pathspec on this shared checkout (`docs/conventions/shared-checkout-commit-sequence.md`); end every commit message with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. `replace_all` or `edits[]` that change more than 10 separate places: the answer must stay small (cap and `"+N more"`), not list every site. Test in Task 1 and Task 2.
2. A CRLF file, and a file without a final newline: ranges must match what `read_file` numbers. Test in Task 1.
3. A write that changes nothing (old text equals new text): `lines` is `[]`, not a range. Test in Task 1 and Task 2.
4. A file whose language codescout cannot parse (`.txt`, `.md`): `checked` must be `[]`, never `syntax`. Test in Task 2.
5. A held write (`pending_ack`): no `lines`, no `checked`, because nothing was written. Test in Task 1.

---

### Task 1: `write_report` module

**Files:**
- Create: `src/tools/write_report.rs` (with its `#[cfg(test)] mod tests`)
- Modify: `src/tools/mod.rs` (add `pub(crate) mod write_report;` beside `pub(crate) mod edit_repair;`)

**Interfaces:**
- Produces:
  - `pub(crate) enum Check { Syntax, Symbols }` with `fn as_str(self) -> &'static str` (`"syntax"`, `"symbols"`).
  - `pub(crate) fn changed_lines(before: &str, after: &str) -> Vec<String>`: the capped post-write ranges.
  - `pub(crate) fn whole_file_lines(content: &str) -> Vec<String>`: `["1-N"]` for N > 0 lines, `[]` for empty content.
  - `pub(crate) fn annotate(answer: Value, lines: Vec<String>, checked: &[Check]) -> Value`: promotes a bare string answer to `{"status": <it>}`, inserts `lines` and `checked`, keeps every other field; returns the answer unchanged when it carries `pending_ack` or is neither string nor object.

- [ ] **Step 1: Write the failing tests** in `src/tools/write_report.rs`:

```rust
#[test] fn one_changed_line_is_its_own_range() {
    assert_eq!(changed_lines("a\nb\nc\n", "a\nB\nc\n"), vec!["2-2"]);
}
#[test] fn a_grown_block_names_its_new_extent() {
    assert_eq!(changed_lines("a\nb\nc\n", "a\nx\ny\nz\nc\n"), vec!["2-4"]);
}
#[test] fn a_pure_deletion_names_the_line_before_the_seam() {
    assert_eq!(changed_lines("a\nb\nc\nd\ne\n", "a\nb\nd\ne\n"), vec!["2-2"]);
    assert_eq!(changed_lines("a\nb\n", "b\n"), vec!["1-1"]);
}
#[test] fn separate_hunks_are_separate_ranges() {
    assert_eq!(changed_lines("1\n2\n3\n4\n5\n", "X\n2\n3\n4\nY\n"), vec!["1-1", "5-5"]);
}
#[test] fn more_than_ten_ranges_are_capped() {
    let before: String = (0..30).map(|i| format!("{i}\n")).collect();
    let after: String = (0..30).map(|i| if i % 2 == 0 { format!("x{i}\n") } else { format!("{i}\n") }).collect();
    let got = changed_lines(&before, &after);
    assert_eq!(got.len(), 11);
    assert_eq!(got[0], "1-1");
    assert_eq!(got[10], "+5 more");
}
#[test] fn no_change_is_no_range() { assert!(changed_lines("a\nb\n", "a\nb\n").is_empty()); }
#[test] fn an_emptied_file_has_no_range() { assert!(changed_lines("a\nb\n", "").is_empty()); }
#[test] fn crlf_and_a_missing_final_newline_count_like_read_file() {
    assert_eq!(changed_lines("a\r\nb\r\nc\r\n", "a\r\nB\r\nc\r\n"), vec!["2-2"]);
    assert_eq!(changed_lines("a\nb", "a\nB"), vec!["2-2"]);
}
#[test] fn whole_file_counts_lines() {
    assert_eq!(whole_file_lines("a\nb\nc\n"), vec!["1-3"]);
    assert_eq!(whole_file_lines("a\nb"), vec!["1-2"]);
    assert!(whole_file_lines("").is_empty());
}
#[test] fn annotate_promotes_ok_and_keeps_fields() {
    let a = annotate(json!("ok"), vec!["2-4".into()], &[Check::Syntax]);
    assert_eq!(a, json!({"status": "ok", "lines": ["2-4"], "checked": ["syntax"]}));
    let b = annotate(json!({"status": "ok", "warning": "W"}), vec![], &[]);
    assert_eq!(b, json!({"status": "ok", "warning": "W", "lines": [], "checked": []}));
}
#[test] fn annotate_leaves_a_held_write_alone() {
    let held = json!({"pending_ack": "@ack_x"});
    assert_eq!(annotate(held.clone(), vec!["1-1".into()], &[Check::Syntax]), held);
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run: `scripts/with-slot.sh cargo test --lib write_report`
Expected: FAIL to compile (`changed_lines` not found).

- [ ] **Step 3: Implement the four items in `src/tools/write_report.rs`**

`changed_lines`: `git2::Patch::from_buffers(before.as_bytes(), None, after.as_bytes(), None, Some(DiffOptions::new().context_lines(0)))`; for each hunk, `new_lines() > 0` gives `"{new_start}-{new_start + new_lines - 1}"`, `new_lines() == 0` gives the seam `"{s}-{s}"` with `s = new_start().max(1)`; an empty `after` gives `[]`. Cap at 10 as in Global Constraints. If `from_buffers` returns an error, return `[]` (the answer then claims nothing). `whole_file_lines` counts `content.lines()`.

- [ ] **Step 4: Run the tests and see them pass**

Run: `scripts/with-slot.sh cargo test --lib write_report`
Expected: PASS, 11 tests. If `a_pure_deletion…` fails on the seam numbers, print the hunk headers and fix the mapping, not the test: the test values are the unified-diff convention (`@@ -3 +2,0 @@`).

- [ ] **Step 5: Commit**

```bash
git add -- src/tools/write_report.rs src/tools/mod.rs
git diff --cached --name-only
git commit -m "feat(tools): write_report: post-write line ranges and the checks a write passed (CAP-18)" -- src/tools/write_report.rs src/tools/mod.rs
```

---

### Task 2: `edit_file` answers carry `lines` and `checked`

**Files:**
- Modify: `src/tools/edit_file/mod.rs` (`impl Tool for EditFile/call`: batch and `insert` paths; `perform_edit`: normalized, repaired, warning and plain paths)
- Modify: `src/tools/markdown/edit_markdown.rs` (`edit`)
- Test: `src/tools/edit_file/tests.rs`

**Interfaces:**
- Consumes: `write_report::{changed_lines, annotate, Check}` (Task 1).

`checked` per path (the facts this task must keep true):

| path | `checked` |
|---|---|
| single exact edit, no `warning`, language detected | `["syntax"]` |
| single exact edit with `warning`, or no language | `[]` |
| repaired path (`REPAIR_NOTE`) | `[]` (the indentation scan does not run there) |
| whitespace-normalized path, language detected and not Python | `["syntax"]`; Python `[]` (`has_syntax_errors` only) |
| batch `edits[]`, language detected, `broke_syntax == false` | `["syntax"]`; else `[]` |
| `insert: prepend/append` | `[]` |
| markdown heading edit (`edit_markdown::edit`) | `[]` |

`lines` is always `changed_lines(<content before>, <content written>)`.

- [ ] **Step 1: Write the failing tests** in `src/tools/edit_file/tests.rs`, using the file's existing context helper:

- `edit_file_answer_names_post_write_lines_and_syntax`: a `.rs` file `"fn a() {\n    1;\n}\n"`, `old_string: "    1;\n"`, `new_string: "    1;\n    2;\n    3;\n"` → `out["lines"] == json!(["3-4"])`, `out["checked"] == json!(["syntax"])`.
- `edit_file_on_text_without_a_parser_checks_nothing`: a `.txt` file, one line changed → `checked == json!([])`, `lines == json!(["2-2"])` for a change on line 2.
- `edit_file_syntax_warning_is_not_listed_as_checked`: a `.rs` edit that introduces an unbalanced `{` in a non-structural line (reuse the fixture of the existing `SYNTAX_WARNING` test) → `out["warning"]` present, `checked == json!([])`.
- `edit_file_replace_all_over_twelve_sites_is_capped`: a `.txt` file with 12 separated lines `x` → `replace_all` → `lines.len() == 11`, last `"+2 more"`, `out["replaced"]` unchanged.
- `edit_file_batch_names_each_edited_place`: `.rs` file, `edits[]` changing line 1 and line 5 → `lines == json!(["1-1", "5-5"])`, `checked == json!(["syntax"])`.
- `edit_file_identical_replacement_names_no_lines`: `old_string == new_string` → `lines == json!([])`.
- `edit_file_append_names_the_appended_lines`: 3-line `.txt`, `insert: "append"`, `new_string: "d\ne\n"` → `lines == json!(["4-5"])`, `checked == json!([])`.
- `markdown_heading_edit_names_lines_and_checks_nothing`: a `.md` with `## A` and `## B`, `heading: "## B"`, `action: "replace"`, one-line body → `lines` names the body line, `checked == json!([])`.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib edit_file::tests::edit_file_ markdown_heading_edit_names`
Expected: FAIL (`out["lines"]` is `null`).

- [ ] **Step 3: Annotate each success return** with `write_report::annotate(answer, changed_lines(&before, &written), &checked)`, `checked` from the table. Apply it before `with_replaced` so `replaced` stays on the object. Every success return of these two functions must pass through `annotate`; the error paths do not change.

- [ ] **Step 4: Run the new tests and the whole module**

Run: `scripts/with-slot.sh cargo test --lib edit_file:: markdown::`
Expected: PASS. Existing tests that assert `out == json!("ok")` now fail: change each to assert `out["status"] == "ok"` plus the new fields, and count them in the commit message.

- [ ] **Step 5: Commit**

```bash
git add -- src/tools/edit_file/mod.rs src/tools/edit_file/tests.rs src/tools/markdown/edit_markdown.rs
git diff --cached --name-only
git commit -m "feat(edit_file): the answer names the post-write lines and the checks that passed (CAP-18)" -- src/tools/edit_file/mod.rs src/tools/edit_file/tests.rs src/tools/markdown/edit_markdown.rs
```

---

### Task 3: `create_file` answers carry `lines` and `checked`

**Files:**
- Modify: `src/tools/create_file.rs` (`impl Tool for CreateFile/call`, the final `Ok(json!("ok"))`)
- Test: `src/tools/create_file.rs` (`mod tests`)

**Interfaces:**
- Consumes: `write_report::{whole_file_lines, annotate}` (Task 1).

- [ ] **Step 1: Write the failing tests**
- `create_file_answer_names_the_whole_file_and_checks_nothing`: content `"a\nb\nc\n"` → `out["lines"] == json!(["1-3"])`, `out["checked"] == json!([])`.
- `create_file_overwrite_names_the_whole_file`: overwrite an existing 10-line file with 2 lines (`force: true`) → `lines == json!(["1-2"])`.
- `create_file_empty_names_no_lines`: content `""` → `lines == json!([])`.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib create_file::tests::create_file_`
Expected: FAIL.

- [ ] **Step 3: Return `annotate(json!("ok"), whole_file_lines(content), &[])`** in place of `Ok(json!("ok"))`. `create_file` runs no syntax check, so `checked` is always `[]`.

- [ ] **Step 4: Run the module's tests**

Run: `scripts/with-slot.sh cargo test --lib create_file::`
Expected: PASS after the `json!("ok")` assertions are updated as in Task 2 Step 4.

- [ ] **Step 5: Commit**

```bash
git add -- src/tools/create_file.rs
git diff --cached --name-only
git commit -m "feat(create_file): the answer names the lines written and that nothing was checked (CAP-18)" -- src/tools/create_file.rs
```

---

### Task 4: `edit_code` answers carry `lines` and `checked`

**Files:**
- Modify: `src/tools/symbol/edit_code.rs` (`EditCode/do_replace`, `EditCode/do_insert`, `EditCode/do_remove`)
- Test: `src/tools/symbol/tests.rs`

**Interfaces:**
- Consumes: `write_report::{changed_lines, annotate, Check}` (Task 1).

`checked` per action: `replace` and `remove` with `CorruptionVerdict::Clean` → `["syntax", "symbols"]`; with `Unverified` → `[]` (the existing `corruption_check: "skipped"` and `hint` stay). `insert` with a detected language → `["syntax"]` (the `syntax_regressed` refusal ran); no language → `[]`. `lines` is `changed_lines(&content, <file after the write>)`; `replace` and `remove` already read the file back, `insert` has `final_content`.

- [ ] **Step 1: Write the failing tests**, on the mock-LSP pattern of `edit_code_replace_reports_a_symbol_the_body_added_outside_the_target` (same file, same fixture `"fn a() -> u8 {\n    1\n}\nfn b() -> u8 {\n    2\n}\n"`):
- `edit_code_replace_answers_the_new_lines_and_keeps_the_old_range`: replace `a` with `"fn a() -> u8 {\n    let x = 1;\n    let y = x;\n    y\n}"` → `out["lines"] == json!(["2-4"])`, `out["replaced_lines"] == "1-3"`, `out["checked"] == json!(["syntax", "symbols"])`.
- `edit_code_remove_names_the_seam`: remove `a` → `out["lines"]` is `["1-1"]` (seam at the top of the file; adjust the expected value only if the remove path also drops a blank separator line, and say so in the test comment), `checked == json!(["syntax", "symbols"])`, `removed_lines` unchanged.
- `edit_code_insert_names_the_inserted_lines`: insert `"fn c() -> u8 {\n    3\n}"` after `b` → `lines` covers exactly the inserted lines (and the separator blank line if `do_insert` adds one), `checked == json!(["syntax"])`.
- Extend `finish_replace_response`'s `Unverified` test (around `src/tools/symbol/tests.rs:13509`) only if `checked` is set inside `finish_replace_response`; otherwise add `edit_code_unverified_replace_checks_nothing` at the call site level.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib symbol::tests::edit_code_`
Expected: FAIL (`out["lines"]` is `null`).

- [ ] **Step 3: Annotate the three success responses** with `annotate(response, changed_lines(&content, &after), &checked)`. Annotate after `finish_replace_response` and `attach_advice`, so the `hint` contract of `finish_replace_response` (bug `b2eaa51eba0cec2a`) is untouched. `format_compact` and its `format_*` functions do not change.

- [ ] **Step 4: Run the symbol tests**

Run: `scripts/with-slot.sh cargo test --lib symbol::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add -- src/tools/symbol/edit_code.rs src/tools/symbol/tests.rs
git diff --cached --name-only
git commit -m "feat(edit_code): replace, insert and remove name the post-write lines and the checks that passed (CAP-18)" -- src/tools/symbol/edit_code.rs src/tools/symbol/tests.rs
```

---

### Task 5: The guide section, the tracker, and the gate

**Files:**
- Modify: `src/prompts/guides/progressive-disclosure.md` (a new section after `## Reading a buffer`)
- Modify (through `codescout call doc update`, never directly): `docs/trackers/capability-proposals.md`, CAP-18 section and Index row

- [ ] **Step 1: Add the section**, with a new segment marker and a `serves` line, so it arrives once per session on the first write:

```markdown
<!-- @seg write-answer-lines-checked -->
## What a write answer says
<!-- serves: create_file, edit_file, edit_code -->

`lines` names the lines the write changed, in the file as it is now (`"313-372"`; at most 10, then `"+N more"`). `checked` names the checks that ran and passed: `syntax` (the edit added no parse error), `symbols` (no symbol was lost). Use `lines` for the next edit instead of reading the file again. An empty `checked` means only that the bytes were written: read the file if the result matters.
```

- [ ] **Step 2: Run the prompt tests**

Run: `scripts/with-slot.sh cargo test --lib prompts::`
Expected: PASS. A failure on a segment registry, a section-serves check or a size cap names its own fix: follow it; do not raise a cap (`src/prompts/README.md`, rule 8).

- [ ] **Step 3: Check delivery in the built binary**: build, then make one `edit_file` call in a fresh MCP session and see `§ What a write answer says` auto-injected in its answer. Expected: present on the first write call, absent on the second.

- [ ] **Step 4: Run the gate**

Run: `./scripts/gate.sh` (in the background; the companion hook wakes the session)
Expected: exit 0.

- [ ] **Step 5: Mark CAP-18 shipped** with `codescout call doc '{"action":"update","id":"capability-proposals","patch":{"body_edits":[…]}}'`: the CAP-18 `**Status:**` line becomes `shipped, <date>, <commit SHAs of Tasks 1-5>`, and the Index row's status column the same.

- [ ] **Step 6: Commit**

```bash
git add -- src/prompts/guides/progressive-disclosure.md docs/trackers/capability-proposals.md
git diff --cached --name-only
git commit -m "docs(prompts): the write answer's lines and checked, delivered on the first write; CAP-18 shipped" -- src/prompts/guides/progressive-disclosure.md docs/trackers/capability-proposals.md
```

## After release

The spec's falsifier: 30 days after the release, re-run the re-read query of the spec (`.codescout/usage.db`, next call is `read_file`/`symbols` on the path just written) and compare with 1278 re-reads in 30 days. File the result in `runtime/residuals` at release time as a revisit entry, so it is not forgotten.
