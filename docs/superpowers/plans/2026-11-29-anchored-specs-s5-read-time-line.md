---
kind: plan
status: draft
title: 'Anchored specs, S5: a read-time line when a spec or plan rests on code that changed'
tags:
- anchors
- specs
- engines
---

# Anchored Specs (S5, read-time line) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a codescout tool call names a live spec or plan whose anchors changed or are gone, the answer carries one line that names the targets and the repair, once per agent per state of drift.

**Architecture:** A new push engine `stale-anchors`, beside `anchored-entries`, with its own corpus (the registry skips a row whose corpus an earlier row claimed, so a second corpus on `anchored-entries` would never run). `call_content` computes the drift of the named document on the blocking pool, next to the `anchored` lookup and from the same `anchored_path`, and hands it to the emitter through `PostCtx`. The judge is the existing `anchor_reasons`, opened to a plain anchor list.

**Tech Stack:** Rust; the engines registry (`src/engines/mod.rs`, `src/engines/coordinator.rs`, `src/engines/emitters.rs`); `call_content` in `src/tools/core/types.rs`.

**Spec:** `docs/superpowers/specs/2026-11-29-anchored-specs-design.md`, decision S5, under the operator split (gone at commit, changed at read): S5 is the only place a changed body reaches anyone.

**Depends on:** `docs/superpowers/plans/2026-11-29-anchored-specs-steps-1-2.md` Task 2 (`anchor::document::{in_scope, read_doc_anchors}`) and Task 3 (`codescout anchors`, which the line tells the reader to run). Do not start before both are merged.

## Global Constraints

- One judge: `anchor_reasons` and `hash_in_worktree`; no second hash or comparison.
- In scope and live exactly as `anchor::document::{in_scope, read_doc_anchors}` decide; nothing here restates their rules.
- A fresh document, a document with no anchors, an ended document and a file outside scope give no block (spec anti-goal 3).
- Each block is at most 400 bytes (spec Constraints).
- Agent-facing text states the current situation only, no history (`src/prompts/README.md`).
- The drift lookup never fails the call and never runs under the ledger lock (the rule the `anchored` lookup follows in `call_content`).
- Cite named items in code comments, never line numbers (the lesson recorded in the doc of `PostCtx::overflowing`).

## Review Focus

1. **The reader is the one who amends.** An `edit_file` on the spec is a call that names it; the block must arrive there too, before the edit lands in a later call (the 2026-11-29 failure was an amendment). → test in Task 3.
2. **Drift that changes after it was shown.** The same agent saw "f changed", re-anchored, and later `g` changed: the second drift must show; the same drift must not show twice. → ledger key test in Task 2.
3. **Many or long targets.** A spec with 12 anchors all changed must still give one block of at most 400 bytes, listing what fits and `+k more`. → test in Task 2.
4. **A target in a file with no grammar or that does not parse** gives `AnchorGone` from `hash_in_worktree`, with its `why`; the block says gone with the why, and the call is not slowed or failed. → test in Task 1.
5. **A spec read by `doc(action=read, id=…)`** names no `path`, so it gets no block. This is a known gap of this plan, not a bug; it is written in § Not covered so a reviewer does not count it as missed.

---

### Task 1: The drift of one document

**Files:**
- Modify: `src/librarian/lifecycle/timeline/mod.rs` (beside `anchor_reasons`)
- Create: `src/librarian/lifecycle/anchor/drift.rs`
- Modify: `src/librarian/lifecycle/anchor/mod.rs` (`pub mod drift;`)
- Test: both files' `tests` modules

**Interfaces:**
- Consumes: `anchor::document::{in_scope, read_doc_anchors, DocAnchors}`; `timeline::load::hash_in_worktree(root: &Path, t: &AnchorTarget) -> AnchorState`.
- Produces:
  - `pub fn anchor_list_reasons(anchors: &[Anchor], hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> Vec<Reason>`; `anchor_reasons(meta, hash)` becomes `anchor_list_reasons(&meta.anchors, hash)`, behaviour unchanged.
  - `pub struct DocDrift { pub doc: String, pub total: usize, pub reasons: Vec<Reason> }` (`doc` repo-relative with `/`; `total` = number of anchors; `reasons` only `AnchorChanged` / `AnchorGone`, in anchor order).
  - `pub fn doc_drift(root: &Path, rel_path: &str) -> Option<DocDrift>` — `None` unless `in_scope(rel_path)`, the file reads, `read_doc_anchors` says live with at least one anchor, and `anchor_list_reasons` is non-empty. Use one `WorktreeHasher` for the call so each target file is read and parsed once.

- [ ] **Step 1: Write the failing tests**

```rust
// timeline/mod.rs tests
#[test]
fn anchor_list_reasons_matches_anchor_reasons_on_an_entry() { /* same anchors through both; equal vectors */ }

// anchor/drift.rs tests — temp git repo; src/a.rs = "fn f() { 1 }\nfn g() { 2 }\n"; spec at
// docs/superpowers/specs/s.md anchored (by hand, hash from hash_text(target_text)) at src/a.rs#f and src/a.rs#g
#[test] fn a_fresh_spec_has_no_drift() { assert!(doc_drift(root, "docs/superpowers/specs/s.md").is_none()); }
#[test] fn a_changed_body_is_reported_as_changed() {
    // rewrite f's body
    let d = doc_drift(root, "docs/superpowers/specs/s.md").unwrap();
    assert_eq!(d.total, 2);
    assert_eq!(d.reasons, vec![Reason::AnchorChanged { target: "src/a.rs#f".into() }]);
}
#[test] fn a_removed_symbol_is_reported_as_gone_with_its_why() { /* remove g; reasons[0] is AnchorGone{target:"src/a.rs#g", why} and why is non-empty */ }
#[test] fn a_target_in_a_file_with_no_grammar_is_gone_not_a_failure() { /* anchor data.xyz#k; Some(..) with AnchorGone */ }
#[test] fn an_ended_spec_has_no_drift() { /* status: archived + changed f; None */ }
#[test] fn a_file_outside_scope_has_no_drift() { /* docs/notes.md with stale anchors; None */ }
#[test] fn a_spec_with_no_anchors_has_no_drift() { /* None */ }
```

- [ ] **Step 2: Run `cargo test --lib lifecycle::anchor::drift` and `cargo test --lib timeline::tests::anchor_list` — compile failure (missing items)**

- [ ] **Step 3: Implement `anchor_list_reasons`, then `drift.rs`**

- [ ] **Step 4: Run `cargo test --lib lifecycle` — all pass, the existing timeline tests unchanged**

- [ ] **Step 5: Commit**

```bash
git add src/librarian/lifecycle/timeline/mod.rs src/librarian/lifecycle/anchor/drift.rs src/librarian/lifecycle/anchor/mod.rs
git commit -m "feat(anchors): the drift of one spec or plan, judged by anchor_reasons over a plain anchor list" -- src/librarian/lifecycle/timeline/mod.rs src/librarian/lifecycle/anchor/drift.rs src/librarian/lifecycle/anchor/mod.rs
```

---

### Task 2: The engine `stale-anchors` and its emitter

**Files:**
- Modify: `src/engines/mod.rs` (`Corpus::DocumentAnchors`, a new `EngineDecl`, `owns_stale_anchors_key`, the module doc's row counts, `registry_order_is_delivery_precedence`)
- Modify: `src/engines/coordinator.rs` (`PostCtx` gains `pub doc_drift: Option<&'a DocDrift>`; every `PostCtx` literal in tests gains `doc_drift: None`)
- Modify: `src/engines/emitters.rs` (`emit_stale_anchors`, `STALE_BLOCK_MAX`)
- Test: `src/engines/emitters.rs` and `src/engines/mod.rs` `tests` modules

**Interfaces:**
- Consumes: `DocDrift`, `Reason` (Task 1).
- Produces:
  - `Corpus::DocumentAnchors` — doc comment: "The anchors of the live specs and plans under `docs/superpowers/`, judged from disk by `lifecycle::anchor::drift::doc_drift`."
  - `EngineDecl { id: "stale-anchors", key: RetrievalKey::Path, corpus: Corpus::DocumentAnchors, mode: Mode::Push, writes_at: &["engines::emitters"], owns_key: owns_stale_anchors_key, emit_post: Some(crate::engines::emitters::emit_stale_anchors) }`, placed **right after** `anchored-entries`, so `craft-skills` moves to index 5.
  - `fn owns_stale_anchors_key(key: &str) -> bool { key.starts_with("stale-anchors:") }`
  - `pub(crate) const STALE_BLOCK_MAX: usize = 400;`
  - `pub(crate) fn emit_stale_anchors(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted`

Emitter rules:
- `ctx.doc_drift` is `None` → `Declined`.
- Ledger key: `stale-anchors:<doc>|<target>,<target>…` with the reason targets sorted and joined by `,`. Present in the ledger → `Declined`. Otherwise insert it and claim. (The same drift shows once per agent; a different drift of the same document shows again.)
- Text, changed only (the spec's S5 wording):
  `<!-- anchors of {doc}: {n} of {total} changed since written: {t} changed; {t} changed. Check them against the code before you build on this document; then codescout anchors {doc} --reaffirm -->`
- Text, at least one gone (a gone target cannot be re-hashed):
  `<!-- anchors of {doc}: {n} of {total} changed since written: {t} changed; {t} gone ({why}). Check them against the code before you build on this document; then codescout anchors {doc} --anchor <targets> (a gone target needs a new one) -->`
- `{n}` = number of reasons. Items are added in reason order while the whole block stays within `STALE_BLOCK_MAX` bytes; when one does not fit, the rest become `+{k} more` (counted in the same limit; if even the first item does not fit, the list is only `+{n} more`).
- One `trailing_block`, no hint, as `emit_anchored_entries` does.

- [ ] **Step 1: Write the failing tests** (a `stale_ctx(value, drift)` helper modelled on `anchored_ctx`)

```rust
#[test] fn a_changed_target_gives_the_reaffirm_line() {
    // drift: doc "docs/superpowers/specs/s.md", total 3, [Changed src/a.rs#f]
    assert_eq!(text, "\n<!-- anchors of docs/superpowers/specs/s.md: 1 of 3 changed since written: src/a.rs#f changed. Check them against the code before you build on this document; then codescout anchors docs/superpowers/specs/s.md --reaffirm -->");
}
#[test] fn a_gone_target_gives_the_anchor_line_with_its_why() { /* [Gone src/a.rs#g "no symbol g"]; text contains "src/a.rs#g gone (no symbol g)" and "--anchor <targets> (a gone target needs a new one)"; no "--reaffirm" */ }
#[test] fn no_drift_declines() { /* doc_drift: None → Declined */ }
#[test] fn the_same_drift_shows_once_per_ledger() { /* second call with same drift → Declined */ }
#[test] fn a_new_drift_of_the_same_document_shows_again() { /* first [Changed f], then [Changed f, Changed g] → Claimed both times */ }
#[test] fn twelve_long_targets_fit_in_one_block_of_at_most_400_bytes() {
    // 12 Changed targets like "src/librarian/lifecycle/anchor/some_long_module_name.rs#Type/method_N"
    assert!(text.len() <= STALE_BLOCK_MAX);
    assert!(text.contains(" more"));
}

// engines/mod.rs — update the existing registry test:
// ids == ["session-opener","guide-sections","operator-rules","anchored-entries","stale-anchors","craft-skills"]
// take(5).all(emit_post.is_some()) and ENGINES[5].emit_post.is_none()
#[test] fn the_stale_anchors_engine_owns_only_its_prefix() { /* owners_of("stale-anchors:x|y") == [stale-anchors]; owners_of("anchored:x") excludes it */ }
```

Also run the registry's existing key-ownership checks (the test near the message "widen the owning engine's `owns_key`"): every key `emit_stale_anchors` writes must have exactly one owner.

- [ ] **Step 2: Run `cargo test --lib engines` — compile failure, then the registry test fails on the ids**

- [ ] **Step 3: Implement**: the corpus variant, the row, `owns_stale_anchors_key`, the `PostCtx` field (and `doc_drift: None` in every existing literal), `emit_stale_anchors`; update the module doc of `src/engines/mod.rs` from "Four of the five rows" to the new counts, and `take(4)`/`ENGINES[4]` to `take(5)`/`ENGINES[5]` in the test and its messages.

- [ ] **Step 4: Run `cargo test --lib engines` — all pass**

- [ ] **Step 5: Commit**

```bash
git add src/engines/mod.rs src/engines/coordinator.rs src/engines/emitters.rs
git commit -m "feat(engines): stale-anchors pushes one line when a named spec or plan rests on code that changed" -- src/engines/mod.rs src/engines/coordinator.rs src/engines/emitters.rs
```

---

### Task 3: Wire the drift into `call_content`

**Files:**
- Modify: `src/tools/core/types.rs` (`call_content`: the block that computes `anchored_path` and `anchored`, and the `PostCtx` literal)
- Test: `src/tools/core/tests.rs` (beside the `anchored-entries` section, which has `anchored_project()` and `a_read_of_an_anchored_file_carries_the_entry_line`)

**Interfaces:**
- Consumes: `doc_drift(root, rel)` (Task 1); `PostCtx::doc_drift` (Task 2); the existing `anchored_path: Option<String>` and `anchor_root: Option<PathBuf>`.
- Produces: no new public item.

- [ ] **Step 1: Write the failing tests** (a `drift_project()` helper modelled on `anchored_project()`: a project with `src/a.rs` and `docs/superpowers/specs/s.md` anchored at `src/a.rs#f`, committed; then f's body rewritten on disk)

```rust
#[tokio::test] async fn a_read_of_a_drifted_spec_carries_the_stale_anchors_line() {
    // read_file(path="docs/superpowers/specs/s.md"); the answer's trailing text contains
    // "anchors of docs/superpowers/specs/s.md: 1 of 1 changed since written: src/a.rs#f changed"
}
#[tokio::test] async fn an_edit_of_a_drifted_spec_carries_the_line_too() { /* edit_file on the spec (any small text edit) → the line is present */ }
#[tokio::test] async fn the_second_read_by_the_same_agent_has_no_line() { /* two read_file calls, same ctx → only the first carries it */ }
#[tokio::test] async fn a_read_of_a_fresh_spec_has_no_line() { /* f unchanged → absent */ }
#[tokio::test] async fn a_read_of_the_code_file_still_gets_the_box_line_and_no_stale_line() {
    // a box entry anchored at src/a.rs as in anchored_project(); read_file(src/a.rs): the anchored-entries
    // block is present, the stale-anchors block is absent (drift is computed only for an in-scope document)
}
```

- [ ] **Step 2: Run `cargo test --lib tools::core::tests::a_read_of_a_drifted_spec` — fails: the line is absent**

- [ ] **Step 3: Implement**: after `anchored` is computed, compute `let doc_drift: Option<DocDrift>` with `(anchored_path, anchor_root)` both `Some` → `tokio::task::spawn_blocking(move || doc_drift(&root, &rel))`, a join error → `None` with a `tracing::debug!` (the lookup never fails the call); pass `doc_drift: doc_drift.as_ref()` in the `PostCtx` literal.

- [ ] **Step 4: Run `cargo test --lib tools::core` — all pass, including the existing `anchored-entries` tests**

- [ ] **Step 5: Live check in this checkout** (after `codescout anchors` anchored the lifetimes spec in steps 1–2 Task 5): change the body of one anchored symbol in a scratch worktree, start the built server there, `read_file` the lifetimes spec through a codescout client, and see the line once. Revert.

- [ ] **Step 6: Commit**

```bash
git add src/tools/core/types.rs src/tools/core/tests.rs
git commit -m "feat(anchors): a call that names a drifted spec or plan carries the stale-anchors line" -- src/tools/core/types.rs src/tools/core/tests.rs
```

---

## Not covered by this plan

- A spec read through `doc(action=read, id=…)` names no `path` and gets no line. Covering it needs the id resolved to a path in `call_content`; a later change if the measurement shows reads by id.
- S3 (the edit-time push of documents anchored at a code file) and S6 (the writer's line): the next plan.

## Self-review (writer, 2026-11-29)

- Spec coverage: S5 block text → Task 2; "once per agent per document" → Task 2 ledger key, refined so a new drift shows again (writer's call, recorded here); fresh gives nothing → Tasks 1 and 3; spec test 6 → Task 3; the 400-byte constraint → Task 2.
- Writer's calls beyond the spec: a separate engine (corpus exclusivity of `run_post_in`); any call naming the document, not only reads (Review Focus 1); the gone variant of the text names `--anchor`, because `--reaffirm` cannot re-hash a gone target.
- Types: `DocDrift`, `doc_drift`, `anchor_list_reasons`, `emit_stale_anchors`, `STALE_BLOCK_MAX`, `Corpus::DocumentAnchors` are spelled the same in every task.
