# A Collection Names Its Scripts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box <box>/<collection>` says how many scripts the files of its entries hold.

**Architecture:** `script_index.rs` counts the scripts below `files/<entry-key>/`; `open_box` prints one line and one JSON key from that count.

**Tech Stack:** Rust, the `codescout box` CLI.

**Spec:** `docs/superpowers/specs/2026-12-23-collection-names-its-scripts-design.md`

## Global Constraints

- Line, verbatim: ``scripts: 43 in the files of 30 entries; `codescout box quality/probes show <entry>` prints their paths``. With one: `1 in the files of 1 entry`.
- Extensions: `py`, `ts`, `js`, `mjs`, `cjs`, `sh`, ASCII case ignored. A file with a `tests` or `__pycache__` folder in its path below the entry does not count. `.hidden/` does not count.
- JSON: `"entry_scripts": {"count": N, "entries": M}`, absent when N is 0. `READ_SCHEMA_VERSION` stays.
- No new verb.

## Review Focus

- A file directly in `files/`, below no entry folder: not counted.
- A link loop below an entry folder: no hang (the existing `walk_files` follows no folder link).
- An entry folder with data files only: not counted as an entry with scripts.
- A collection with both `scripts/index.md` and entry scripts: both lines are printed.

### Task 1: Count and show

**Files:**
- Modify: `src/cli/boxes/files.rs` (`walk_files`, `Walked` and its `path` become `pub(super)`)
- Modify: `src/cli/boxes/script_index.rs`, `src/cli/boxes/open.rs` (tests in the same files)
- Modify: `docs/conventions/box-harness-reference.md` (§ The files of an entry), `docs/boxes/quality/probes/readme.md` (§ Rules)

**Interfaces:**
- Produces: `pub fn entry_scripts(root: &Path, collection_dir: &str) -> Option<(usize, usize)>` in `script_index.rs`: scripts, then entries that hold one; `None` when there is none.

- [ ] **Step 1:** Write the failing tests: `entry_scripts_counts_scripts_and_the_entries_that_hold_them`, `entry_scripts_is_none_without_a_script` (`script_index.rs`); `entry_scripts_are_named_in_the_open_view`, `one_entry_script_reads_in_the_singular`, and `entry_scripts` absent in `a_collection_without_an_index_prints_no_scripts_line` (`open.rs`).
- [ ] **Step 2:** Run `scripts/with-slot.sh cargo test --lib entry_script`. Expected: it does not compile, `entry_scripts` is not defined.
- [ ] **Step 3:** Implement `entry_scripts` and call it in `open_box`, after the `scripts_index` line and key.
- [ ] **Step 4:** Run `scripts/with-slot.sh cargo test --lib cli::boxes`. Expected: all pass.
- [ ] **Step 5:** Update the two documents.
- [ ] **Step 6:** Build, run the binary on `quality/probes`, and compare its counts with `find`.
- [ ] **Step 7:** Commit; review of the branch on Opus; file the residual for step 2 of the spec (move of the four scripts, due 2026-12-30).
