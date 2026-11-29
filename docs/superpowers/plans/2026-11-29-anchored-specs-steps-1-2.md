---
kind: plan
status: draft
title: 'Anchored specs, build steps 1 and 2: codescout anchors <doc> and the gone-target commit gate'
tags:
- anchors
- specs
- pre-commit
---

# Anchored Specs (steps 1–2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A spec or plan under `docs/superpowers/` can carry anchors written by `codescout anchors <doc>`, and a commit that removes or renames an anchored target is warned by `codescout anchor-gate --staged`.

**Architecture:** Reuse the box anchor model as it is: `parse_target`, `Anchor`, `prepare`, `target_text`, `hash_in_worktree`. Split the frontmatter write of `set_anchors` into a core that needs no entry fields. A small library module knows which documents are in scope and live. Two thin CLI commands sit on top, modelled on `codescout key-gate`, and one pre-commit script warns.

**Tech Stack:** Rust (clap subcommands in `src/main.rs`), git CLI, bash pre-commit scripts.

**Spec:** `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (approved 2026-11-29). Build steps 1 (S1, S2) and 2 (S4). S3, S5 and S6 are a later plan.

## Global Constraints

- One anchor format, one hash (`hash_text`), one judge; no second writer of the `anchors` key beside the write core of `src/librarian/lifecycle/write.rs`.
- In scope: `.md` files under `docs/superpowers/specs/` or `docs/superpowers/plans/`, no path component starting with `.`.
- Live unless frontmatter `status:` is one of `archived`, `done`, `complete`, `shipped`, `superseded`, `validated`; a missing `status:` or missing frontmatter counts as live.
- `prepare`'s rule stays: a target is hashed only when its file is committed as it is (`PrepareError::Differs` otherwise).
- The gate warns only when a target can be cut at `HEAD` and cannot be cut in the index; it never compares hashes and never refuses a commit.
- The gate reads git only (`git show HEAD:<p>`, `git show :<p>`, `git ls-files`), never the working tree, never compiles; it inherits `GIT_INDEX_FILE`.
- Box entries are not in the gate (spec non-goal).
- Agent-facing text states the current situation only, no history; a refusal is one line `NOT DONE — <reason>; <next step>`; the gate's "cannot ask" is `NOT CHECKED — <reason>`.
- The command commits nothing; it prints the `git add … && git commit …` line to run.

## Review Focus

1. A spec with **no frontmatter** (149 specs, 312 plans): `codescout anchors <doc> --anchor T` must add a block holding only `anchors:` and keep the body byte-identical → test in Task 1.
2. A **`path:line` inside no symbol** (a blank line between functions, or a line past the end): refuse with the line and the file, never anchor the whole file silently → test in Task 2.
3. An anchored file **deleted or moved** by the commit: that is gone, and the gate warns (a rename of a file is the commonest gone) → test in Task 4.
4. A target the gate **cannot judge** (a file with no tree-sitter grammar, a parse failure at `HEAD`): no warning and no failure; one stderr note, exit stays 0 → test in Task 4.
5. A commit of **1,000+ files** (the cutover export touched 1,020): the gate reads only staged files that some live anchor names, so its cost does not grow with the commit → test in Task 4 (a staged file no anchor names is never read).

---

### Task 1: The write core for a document that is not an entry

**Files:**
- Modify: `src/librarian/lifecycle/write.rs` (around `set_anchors`, line ~451; `edit_doc` ~281; `parse_front` ~255)
- Test: `src/librarian/lifecycle/write.rs` (its `tests` module)

**Interfaces:**
- Produces: `pub fn set_document_anchors(doc: &str, anchors: &[Anchor]) -> Result<String, Vec<WriteProblem>>` — writes or removes the `anchors` key with no entry check; on a document with no frontmatter and a non-empty list, it prepends `---\nanchors:\n- <item>\n…\n---\n\n` and keeps the rest byte-identical; on no frontmatter and an empty list, it returns the text unchanged.
- `set_anchors` keeps its signature and behaviour (entry check, then the same frontmatter edit); both call one private closure or helper, so the key is written in one place.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn document_anchors_are_written_on_a_spec_with_no_entry_fields() {
    let doc = "---\nkind: spec\nstatus: draft\ntitle: T\n---\n\n# T\n";
    let a = Anchor::parse("src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000").unwrap();
    let out = set_document_anchors(doc, &[a]).unwrap();
    assert!(out.contains("anchors:\n- src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000\n"));
    assert!(out.ends_with("\n# T\n"));
}

#[test]
fn document_anchors_add_a_block_to_a_file_with_no_frontmatter() {
    let doc = "# Plain spec\n\nbody\n";
    let a = Anchor::parse("src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000").unwrap();
    let out = set_document_anchors(doc, &[a]).unwrap();
    assert_eq!(out, "---\nanchors:\n- src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000\n---\n\n# Plain spec\n\nbody\n");
}

#[test]
fn an_empty_list_on_a_file_with_no_frontmatter_changes_nothing() {
    let doc = "# Plain\n";
    assert_eq!(set_document_anchors(doc, &[]).unwrap(), doc);
}

#[test]
fn set_anchors_still_refuses_a_spec() {
    let doc = "---\nkind: spec\ntitle: T\n---\n";
    assert!(set_anchors(doc, &[]).is_err());
}
```

- [ ] **Step 2: Run them; the first three fail with "cannot find function `set_document_anchors`"**

Run: `cargo test --lib lifecycle::write::tests::document_anchors -- --nocapture` and `cargo test --lib lifecycle::write::tests::an_empty_list`

- [ ] **Step 3: Implement `set_document_anchors`, and make `set_anchors` = `read_entry_ignoring_anchors(doc)?` + the same shared key edit**

The anchor `Anchor::render()` output is the item text. Use the existing frontmatter serializer through `edit_doc` when frontmatter exists; build the new block by hand only in the no-frontmatter case, and keep the blank line after the closing `---`: the second test's expected text is exact, because the spec requires the body to stay byte-identical. An anchor hash is 64 hex digits; `Anchor::parse` refuses a shorter one.

- [ ] **Step 4: Run `cargo test --lib lifecycle::write` — all pass, including the existing `set_anchors` tests**

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/write.rs
git commit -m "feat(anchors): a write core for the anchors key that needs no entry fields" -- src/librarian/lifecycle/write.rs
```

---

### Task 2: Scope, liveness and `path:line` for documents

**Files:**
- Create: `src/librarian/lifecycle/anchor/document.rs`
- Modify: `src/librarian/lifecycle/anchor/mod.rs` (add `pub mod document;`)
- Test: `src/librarian/lifecycle/anchor/document.rs` (`tests` module)

**Interfaces:**
- Produces:
  - `pub const DOC_ROOTS: [&str; 2] = ["docs/superpowers/specs", "docs/superpowers/plans"];`
  - `pub const ENDED_STATUSES: [&str; 6] = ["archived", "done", "complete", "shipped", "superseded", "validated"];`
  - `pub fn in_scope(rel_path: &str) -> bool` — forward-slash repo-relative path; true for a `.md` file under a `DOC_ROOTS` folder with no component starting with `.`.
  - `pub struct DocAnchors { pub anchors: Vec<Anchor>, pub live: bool, pub unread: Vec<String> }` — `unread` holds anchor items that do not parse.
  - `pub fn read_doc_anchors(text: &str) -> DocAnchors` — never fails: no frontmatter gives no anchors and `live: true`.
  - `pub fn resolve_target(root: &Path, raw: &str) -> Result<(String, Option<String>), String>` — `raw` that is `path:N` (N a 1-based line, path not containing `#`) becomes `path#<name_path>` of the innermost symbol whose range holds line N, from `crate::ast::extract_symbols_from_text` over the working-tree text, walking `SymbolInfo::children`; the `Option<String>` is the one-line note `understood path:N as path#name_path`. Any other `raw` passes through unchanged with `None`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn scope_is_the_two_folders_without_hidden_parts() {
    assert!(in_scope("docs/superpowers/specs/2026-11-21-x-design.md"));
    assert!(in_scope("docs/superpowers/plans/2026-11-21-x.md"));
    assert!(!in_scope("docs/superpowers/plans/.claude/notes.md"));
    assert!(!in_scope("docs/boxes/quality/bugs/x.md"));
    assert!(!in_scope("docs/superpowers/specs/x.txt"));
}

#[test]
fn liveness_follows_the_status_and_a_missing_status_is_live() {
    assert!(read_doc_anchors("# no frontmatter\n").live);
    assert!(read_doc_anchors("---\ntitle: T\n---\n").live);
    assert!(read_doc_anchors("---\nstatus: draft\n---\n").live);
    assert!(!read_doc_anchors("---\nstatus: archived\n---\n").live);
    assert!(!read_doc_anchors("---\nstatus: validated\n---\n").live);
}

#[test]
fn anchors_are_read_and_a_bad_item_is_kept_as_unread() {
    let d = read_doc_anchors("---\nanchors:\n- src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000\n- nonsense\n---\n");
    assert_eq!(d.anchors.len(), 1);
    assert_eq!(d.unread, vec!["nonsense".to_string()]);
}

#[test]
fn a_path_line_becomes_the_innermost_symbol() {
    // temp repo with src/a.rs = "struct S;\nimpl S {\n    fn f() {\n        let x = 1;\n    }\n}\n"
    let (t, note) = resolve_target(root, "src/a.rs:4").unwrap();
    assert_eq!(t, "src/a.rs#impl S/f"); // the name_path form extract_symbols_from_text gives; assert the form parse_target accepts
    assert_eq!(note.as_deref(), Some("understood src/a.rs:4 as src/a.rs#impl S/f"));
}

#[test]
fn a_path_line_outside_every_symbol_is_refused() {
    let err = resolve_target(root, "src/a.rs:99").unwrap_err();
    assert!(err.contains("src/a.rs:99"));
}
```

The exact `name_path` string in the fourth test must be the one `Source::cut` resolves (`collect_named`, with `without_impl_qualifiers` as fallback): before writing the assertion, print `extract_symbols_from_text` for that text once and use what it gives, then check that `target_text` cuts it.

- [ ] **Step 2: Run `cargo test --lib anchor::document` — fails to compile (module missing)**

- [ ] **Step 3: Implement the module**

Parse frontmatter with the crate's `frontmatter::parse` (as `write.rs` does). `live` reads `status` as a string and checks `ENDED_STATUSES`. `resolve_target` reads the file under `root` through the read door (`crate::librarian::read_door::for_project(root).text(..)`): the gate `no_librarian_production_read_bypasses_the_read_door` refuses a raw `std::fs` read in `src/librarian/`.

- [ ] **Step 4: Run `cargo test --lib anchor::document` — all pass**

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/anchor/document.rs src/librarian/lifecycle/anchor/mod.rs
git commit -m "feat(anchors): which documents may carry anchors, when they are live, and path:line targets" -- src/librarian/lifecycle/anchor/document.rs src/librarian/lifecycle/anchor/mod.rs
```

---

### Task 3: `codescout anchors <doc>`

**Files:**
- Create: `src/cli/anchors.rs`
- Modify: `src/cli/mod.rs` (`pub mod anchors;`), `src/main.rs` (a `Commands::Anchors(AnchorsArgs)` variant beside `KeyGate`, with a doc comment that states the exit codes, and its dispatch arm)
- Test: `src/cli/anchors.rs` (`tests`), `tests/cli_anchors.rs` (binary wiring)

**Interfaces:**
- Consumes: `set_document_anchors` (Task 1); `in_scope`, `read_doc_anchors`, `resolve_target` (Task 2); `prepare(root, &[String]) -> Result<Vec<Anchor>, PrepareError>`; `timeline::load::hash_in_worktree(root, &AnchorTarget) -> AnchorState`; `crate::util::fs::atomic_write`.
- Produces:
  - `pub struct AnchorsArgs { pub doc: PathBuf, #[arg(long = "anchor")] pub anchors: Vec<String>, #[arg(long)] pub reaffirm: bool, #[arg(long)] pub project: Option<PathBuf>, #[arg(long)] pub json: bool }`
  - `pub struct Outcome { pub code: i32, pub stdout: String, pub stderr: String }` (`0` done, `2` not done)
  - `pub fn evaluate(args: &AnchorsArgs, cwd: &Path) -> Outcome`, and `pub async fn run(args: AnchorsArgs) -> Result<()>` that prints and exits with `code`.

Behaviour:
- No `--anchor`, no `--reaffirm`: print one line per anchor, `<target> fresh|changed|gone (<why>)`, then `live` or `ended (<status>)`; a document with no anchors prints `no anchors; codescout anchors <doc> --anchor path#symbol (or path:line)`.
- `--anchor T...`: each `T` through `resolve_target` (print each note), then `prepare`, then `set_document_anchors`, `atomic_write`, and print `git add -- <doc> && git commit -m 'docs: anchors of <doc>' -- <doc>`.
- `--reaffirm`: the targets the document already holds (`Anchor::target.to_string()`), through `prepare`, then write as above. With no anchors: `NOT DONE — <doc> has no anchors; give them with --anchor`.
- `--anchor` with `--reaffirm`: `NOT DONE — give --anchor or --reaffirm, not both`.
- `<doc>` not `in_scope`: `NOT DONE — <doc> is not under docs/superpowers/specs or plans; a box entry takes codescout box <key> add|reaffirm --anchor`.
- A `PrepareError` is printed as `NOT DONE — <its Display>` (it already names the fix, for example commit first).

- [ ] **Step 1: Write the failing unit tests** (temp git repo; helper that writes, `git add`, `git commit`)

```rust
#[test] fn showing_a_spec_with_no_anchors_teaches_the_command() { /* code 0, stdout contains "no anchors; codescout anchors" */ }
#[test] fn anchor_writes_the_list_and_prints_the_commit_line() { /* committed src/a.rs with fn f; --anchor src/a.rs#f; file now holds "src/a.rs#f sha256:"; stdout contains "git add -- docs/superpowers/specs/s.md" */ }
#[test] fn a_path_line_target_is_understood_and_said() { /* --anchor src/a.rs:2 ; stdout contains "understood src/a.rs:2 as src/a.rs#f" */ }
#[test] fn show_reports_changed_after_the_symbol_body_changes() { /* anchor, commit, edit body of f, commit; show prints "src/a.rs#f changed" */ }
#[test] fn reaffirm_rehashes_the_held_targets() { /* after the change above, --reaffirm; show prints "src/a.rs#f fresh" */ }
#[test] fn a_document_outside_scope_is_refused_with_the_box_verb() { /* docs/notes.md; code 2; "NOT DONE —" and "codescout box <key>" */ }
#[test] fn an_uncommitted_target_file_is_refused_by_prepare() { /* edit src/a.rs without commit; --anchor src/a.rs#f; code 2; "NOT DONE —" */ }
#[test] fn anchor_and_reaffirm_together_are_refused() { /* code 2 */ }
```

- [ ] **Step 2: Run `cargo test --lib cli::anchors` — fails to compile**

- [ ] **Step 3: Implement `src/cli/anchors.rs`, the `main.rs` variant and arm**

Find the git root as `key_gate::check` does (`lookup_git_root`). Paths printed are repo-relative with `/`.

- [ ] **Step 4: Write `tests/cli_anchors.rs`** with one test: the built binary (`env!("CARGO_BIN_EXE_codescout")`) run as `codescout anchors docs/superpowers/specs/s.md --project <tmp>` exits 0 and prints `no anchors`; the same with `docs/notes.md` exits 2 and stdout starts with `NOT DONE — `. Copy the git helper of `tests/cli_key_gate.rs` (environment scrubbed).

- [ ] **Step 5: Run `cargo test --lib cli::anchors` and `cargo test --test cli_anchors` — all pass**

- [ ] **Step 6: Commit**

```bash
git add src/cli/anchors.rs src/cli/mod.rs src/main.rs tests/cli_anchors.rs
git commit -m "feat(anchors): codescout anchors <doc> shows, sets and re-hashes the anchors of a spec or plan" -- src/cli/anchors.rs src/cli/mod.rs src/main.rs tests/cli_anchors.rs
```

---

### Task 4: `codescout anchor-gate --staged` and its pre-commit step

**Files:**
- Create: `src/cli/anchor_gate.rs`, `scripts/pre-commit-anchor-gate.sh`
- Modify: `src/cli/key_gate.rs` (make `git_stdout` and `git_raw` `pub(crate)` so one helper serves both gates), `src/cli/mod.rs`, `src/main.rs` (`Commands::AnchorGate(AnchorGateArgs)`), `scripts/pre-commit-run.sh` (a `run` line after the key-gate line)
- Test: `src/cli/anchor_gate.rs` (`tests`), `tests/cli_anchor_gate.rs`

**Interfaces:**
- Consumes: `in_scope`, `read_doc_anchors` (Task 2); `target_text(&str, &AnchorTarget) -> Result<String, AnchorError>`; `key_gate::git_stdout`.
- Produces: `pub struct AnchorGateArgs { #[arg(long)] pub project: Option<PathBuf>, #[arg(long)] pub staged: bool, #[arg(long)] pub json: bool }`; `pub fn evaluate(args: &AnchorGateArgs, cwd: &Path) -> Outcome` (`0` no warning, `1` warnings, `2` `NOT CHECKED — <reason>`); `pub async fn run(args: AnchorGateArgs) -> Result<()>`. With `--json`, stdout is one object `{"warnings": [{"doc", "target", "why"}], "notes": [string], "read": [repo-relative paths whose text the gate read with git show, documents excluded]}`.

Algorithm (`--staged`; without it the command prints `NOT CHECKED — anchor-gate judges a commit; pass --staged`):
1. Staged paths: `git diff --cached --name-status -M HEAD` (a rename gives its old path as deleted for this purpose).
2. Documents: `git ls-files -- docs/superpowers/specs docs/superpowers/plans`, filtered by `in_scope`; read each with `git show :<p>`; keep those whose `read_doc_anchors` is live with at least one anchor whose `target.path()` is a staged path. Read no other file.
3. For each such anchor: text at `HEAD` (`git show HEAD:<path>`; absent → skip, it was already gone) and in the index (`git show :<path>`; absent → **gone**, "the file is deleted or moved"). Cut both with `target_text`. `HEAD` cuts and index gives `SymbolNotFound`/`HeadingNotFound` → **gone**. `NoGrammar`/`Unparsable` on either side → no warning, one stderr note `anchor-gate: note: cannot judge <target>`.
4. Output per gone target, grouped by document:
   `anchor-gate: <doc> rests on <target>, which this commit removes. Point the document at what replaced it, or say there that it is gone; after this commit, codescout anchors <doc> --anchor <new targets>.`
   Last line: `anchor-gate: OK — no live document rests on code this commit removes` when none.

- [ ] **Step 1: Write the failing unit tests** (temp repo: `src/a.rs` with `fn f` and `fn g`, spec anchored at `src/a.rs#f`, all committed; then stage a change)

```rust
#[test] fn removing_an_anchored_function_warns_and_names_the_spec() { /* stage a.rs without f; code 1; stdout contains spec path and "src/a.rs#f" */ }
#[test] fn renaming_an_anchored_function_warns() { /* f -> f2; code 1 */ }
#[test] fn changing_the_body_of_an_anchored_function_is_silent() { /* f body changed; code 0 */ }
#[test] fn removing_another_function_in_the_same_file_is_silent() { /* g removed; code 0 */ }
#[test] fn deleting_or_moving_the_anchored_file_warns() { /* git mv src/a.rs src/b.rs; code 1 */ }
#[test] fn an_ended_spec_is_silent() { /* spec status: archived; remove f; code 0 */ }
#[test] fn a_target_already_gone_at_head_is_silent() { /* f removed in an earlier commit; stage an unrelated change to a.rs; code 0 */ }
#[test] fn a_file_with_no_grammar_is_noted_not_warned() { /* anchor at data.xyz#k; stage a change; code 0, stderr "cannot judge" */ }
#[test] fn a_staged_file_no_anchor_names_is_never_read() { /* stage 50 unrelated files plus a body change to src/a.rs; --json; the "read" array is exactly ["src/a.rs"] */ }
```

- [ ] **Step 2: Run `cargo test --lib cli::anchor_gate` — fails to compile**

- [ ] **Step 3: Implement `src/cli/anchor_gate.rs` and the `main.rs` variant and arm; make the two git helpers `pub(crate)`**

- [ ] **Step 4: Write `scripts/pre-commit-anchor-gate.sh`** on the model of `scripts/pre-commit-key-space.sh`: it exits 0 at once when the commit stages nothing, runs `codescout anchor-gate --staged`, prints its stdout on exit 1 and **exits 0** (it warns), degrades open and loudly on a missing binary or exit 2. Add to `scripts/pre-commit-run.sh` after the key-gate line:

```bash
run "warn when a commit removes code that a live document is anchored at" \
    scripts/pre-commit-anchor-gate.sh
```

- [ ] **Step 5: Write `tests/cli_anchor_gate.rs`**: the binary on a temp repo exits 1 with the warning for a removed anchored function, 0 for a body change, 2 with `NOT CHECKED — ` without `--staged`.

- [ ] **Step 6: Run `cargo test --lib cli::anchor_gate`, `cargo test --test cli_anchor_gate`, and `bash scripts/pre-commit-anchor-gate.sh` in a temp repo with a staged removal — the script prints the warning and exits 0**

- [ ] **Step 7: Commit**

```bash
git add src/cli/anchor_gate.rs src/cli/key_gate.rs src/cli/mod.rs src/main.rs scripts/pre-commit-anchor-gate.sh scripts/pre-commit-run.sh tests/cli_anchor_gate.rs
git commit -m "feat(anchors): anchor-gate warns a commit that removes code a live spec or plan is anchored at" -- src/cli/anchor_gate.rs src/cli/key_gate.rs src/cli/mod.rs src/main.rs scripts/pre-commit-anchor-gate.sh scripts/pre-commit-run.sh tests/cli_anchor_gate.rs
```

---

### Task 5: The real case, replayed, and the first anchored spec

**Files:**
- Modify: `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (frontmatter only, through the command)

- [ ] **Step 1: Replay spec test 1 in a scratch clone** (outside the checkout, e.g. under `scripts/resident-scratch.sh anchor-replay`):

```bash
git clone --quiet <checkout> "$S/repo" && cd "$S/repo" && git checkout --quiet a9c76f40f^
# the spec file at that commit has frontmatter; anchor it with the binary built from this branch:
<new codescout> anchors docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md \
  --anchor src/cli/boxes/templates.rs#Lifetime --anchor src/librarian/lifecycle/layout.rs#Lifecycle
git commit -qam "anchor" && git cherry-pick --no-commit a9c76f40f
<new codescout> anchor-gate --staged   # expected: exit 1, warns templates.rs#Lifetime only
git commit -qm a9 && git cherry-pick --no-commit 221f46ca4
<new codescout> anchor-gate --staged   # expected: exit 1, warns layout.rs#Lifecycle
```

If a cherry-pick conflicts, use `git diff a9c76f40f^ a9c76f40f | git apply --index` instead. Record the two outputs in the commit message of Step 3.

- [ ] **Step 2: Anchor the lifetimes spec in this checkout** at the symbols its D1 and D4 rest on today:

```bash
codescout anchors docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md \
  --anchor src/librarian/lifecycle/schema.rs#Lifetime \
  --anchor src/cli/boxes/templates.rs#take_lifetime \
  --anchor src/cli/boxes/core.rs#Session/from_env \
  --anchor src/librarian/lifecycle/layout.rs#place
```

(Use the `name_path` forms `codescout anchors` accepts; `Session/from_env` may need the impl form it reports.)

- [ ] **Step 3: Commit the spec with the line the command printed**, with the replay outputs of Step 1 in the message.

The 26 specs with `status: active` or `approved` are anchored after this plan, one session, one commit per spec; that is operational and not a task here.

---

## Self-review (writer, 2026-11-29)

- Spec coverage: S1 → Task 2; S2 → Tasks 1, 3; S4 → Task 4; tests 1 → Task 5, 2–3 → Task 4, 4 → Tasks 2 and 4, 5 → Task 3; test 8 (box side unchanged) holds because the gate reads no box entry (Task 4 step 2). S3, S5, S6 and tests 6–7 are the next plan.
- Types: `Outcome` is defined separately in each CLI module, as `key_gate` does; `set_document_anchors`, `in_scope`, `read_doc_anchors`, `resolve_target` are named the same in every task.
