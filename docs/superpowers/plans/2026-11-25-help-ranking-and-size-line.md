# Honest help for shared anchors, a ranked related list, and the size line of a capped box — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** (1) The text that an agent reads about `add` and anchors is true for a box that sets `shared_anchor_kinds`, the `related` list ranks its anchor matches so the real duplicate is not cut, and the tests reach the configuration a CLI `add` can reach. (2) The CLI answer of `add`, `edit` and `now` in a box with an `entry_cap` names the size of the entry against the cap.

**Architecture:** Task 1 changes help text, one ordering in `near_entries`, and tests. Task 2 copies two fields of the domain answer (`bytes`, `entry_cap`) into the CLI answer of the three verbs, text and JSON, only for a box that has a cap. No new verb, flag, key or refusal.

**Tech Stack:** Rust; tests in the modules that hold the code.

**Spec:** the deferred minors of the residual `2026-11-25-deferred-minors-of-the-reaffirm-and-shared-anchor-fixes` (`codescout box residuals show <key> --full`, the Task 2 list) and the bug `2026-11-25-the-cli-answer-of-add-edit-and-now-drops-bytes-and-entry-cap` (`codescout box bugs show <key> --full`). The code under change was written by B3 and B6 of `docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md` and by `fde13c3b5`.

## Global Constraints

- A box that sets neither `shared_anchor_kinds` nor `entry_cap` behaves and prints exactly as before.
- A refusal writes nothing.
- Agent-facing text follows the IRON LAW of `CLAUDE.md` (simplicity, token economy, few turns): current situation only, no history words; one line for the size, and only for a box that has a cap.
- No new verb, flag, readme key or refusal.
- Commit only your own files, named one by one (`git add -- <file>`; never a directory, never `-A`), `git commit -m '…' -- <the same files>`, with the trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Peers edit other files in this checkout at the same time; do not touch, stage or revert them.
- One test filter per call: `scripts/with-slot.sh cargo test --lib <one filter>` (`--test <name>` for an integration test). No `./scripts/gate.sh`, no `./scripts/rb.sh`. Clippy: `scripts/with-slot.sh cargo clippy --lib --tests --features local-embed -- -D warnings`. Format only your own files with `rustfmt --edition 2021 <file>`; `git diff --stat` must show only your changes.

## Review Focus

- Task 1: with five live bugs on one file and a new bug that shares the title words of the fourth, the add names that one (the best word match) among the three it shows; the order is deterministic.
- Task 1: the help sentence is true for both a box with `shared_anchor_kinds` and a box without.
- Task 2: a box without `entry_cap` prints no size line and no new JSON field; a box with one prints `bytes: <used> of <cap>` once, after the key, for `add`, `edit` and `now`; a split `add` reports the size of the index entry.

---

### Task 1: honest help, ranked related list, reachable tests

**Files:**
- Modify: `src/cli/boxes/core.rs` (the `add` summary, about line 33)
- Modify: `src/memory/intent/decisions.rs` (the doc comment of `file_decision`, about lines 713-715)
- Modify: `src/memory/intent/boxes.rs` (`near_entries`, about line 404; the `shared_anchor` tests, about lines 2901-2988; the fixture helper `let_findings_share_anchors`)
- Modify: `src/cli/boxes/write.rs` (one new test next to `add_with_distinct_from_files_the_entry_and_names_the_held_entry_as_related`, about line 4961)

**Interfaces:**
- Consumes: `related_by_words(title, other_title) -> Option<usize>` (in `boxes.rs`), `RELATED_SHOWN` (3), the `declared` list of `near_entries`.
- Produces: no new item.

- [ ] **Step 1: Write the failing tests.** (a) In `boxes.rs`: five live entries anchored at one file, titles of different word overlap with the new title; the new entry (a shared kind) shares most words with the fourth-filed one: assert that `related` has three items and that the best word match is among them, first. (b) In `boxes.rs`: a shared-kind new entry beside a held entry of a kind that is NOT in the list: the add succeeds (pins "the NEW entry's kind decides"). (c) In `write.rs`: a CLI add of a second entry with an overlapping anchor, in a box with `anchored_kinds` and `shared_anchor_kinds` both naming the kind, without `distinct_from`: the text output has a line that starts with `related: <held key> [anchor];`. Give the fixture of the existing `shared_anchor` tests `anchored_kinds` for the kind, so it is a configuration a CLI add can reach.
- [ ] **Step 2: Run them, see (a) fail** for the reason of the defect (the unranked order cuts the best match) and (b), (c) pass or fail honestly; report which. If (b) or (c) already pass, they are regression pins: say so.
- [ ] **Step 3: Implement.** In `near_entries`, sort the anchor matches that go to `declared` by `related_by_words(entry.title, &e.title)` score, highest first, newest first within equal scores (the current entry order), before the `take(RELATED_SHOWN)`. Change the `add` summary in `core.rs` so it is true for both cases: `a live entry that holds an overlapping anchor refuses the add, naming it, unless the readme lists the new entry's kind in shared_anchor_kinds (then it is filed and the holder is printed as related:)`, and the clause about `related:` says it lists anchor matches and entries that share words with the title. Keep it one sentence of the existing summary, not a new one. Make the doc comment of `file_decision` say the same, in one clause.
- [ ] **Step 4: Run (a), (b), (c), then the existing `near`, `distinct_from` and `shared_anchor` tests** (one filter per call), see them pass.
- [ ] **Step 5: Clippy, format, commit** the files you changed (named), message `fix(box): the add help is true for a box with shared_anchor_kinds, and the related list ranks its anchor matches`.

### Task 2: the size of an entry against its cap, in the CLI answer

**Files:**
- Modify: `src/cli/boxes/write.rs` (`file()` about lines 953-1253: `done` JSON about 1161-1169, text about 1227-1243)
- Modify: `src/cli/boxes/write/rewrite.rs` (the answer of `box_now` / `box_edit` about lines 566-600, and where the final JSON and text of an edit are built)
- Test: the tests modules of those files

**Interfaces:**
- Consumes: the domain answer already carries `bytes` (the size of the body the write left) and, for a box with a cap, `entry_cap` (`boxes.rs` about lines 286-300, 1791-1805; a split `add` carries the index entry's size).
- Produces: in the CLI answer of `add`, `edit` and `now`, for a box with a cap only: text line `bytes: <used> of <cap>` printed once, after the key line; JSON fields `bytes` and `entry_cap`.

- [ ] **Step 1: Write the failing tests** (CLI level, in the style of the neighbouring tests of `write.rs` / `rewrite.rs`): in a box with `entry_cap: 200`, `add` of a 100 B body prints `bytes: 100 of 200` (check the exact used size the domain reports and copy it, do not recompute); `now` and `edit` print the size after the change; a split `add` prints the size of the index entry; `--json` carries `bytes` and `entry_cap`; in a box WITHOUT a cap neither the text line nor the JSON fields appear (compare the whole output with what the verb printed before, for `add`).
- [ ] **Step 2: Run them and see the cap tests fail** (no size printed), the no-cap test pass.
- [ ] **Step 3: Implement.** Copy `bytes` and `entry_cap` from the domain answer into the CLI answer where `add` builds `done` and its text, and do the same for `edit` and `now` in `rewrite.rs`. Print the line only when `entry_cap` is present. One line, after the key line, before `split:` / `related:`.
- [ ] **Step 4: Run the new tests and the existing `add`, `edit`, `now` CLI tests** (one filter per call: `cli::boxes::write`), see them pass.
- [ ] **Step 5: Probe** in a throwaway repo (the setup is `docs/research/data/2026-11-25-phase-b-review/probe.sh`): a box with `entry_cap: 200`, `add`, `now`, `edit`, and the same in a box without a cap; report the outputs.
- [ ] **Step 6: Clippy, format, commit** the files you changed (named), message `feat(box): the CLI answer of add, edit and now names the size of the entry against the cap of its box`.
