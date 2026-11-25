# A split add validates before it writes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `file_split` refuses, before its first write, every case that it can foresee will fail at a create (a repeated key, a heading with no slug) or that would file a child over the cap (the `**Part of:**` line).

**Architecture:** One function, `file_split` in `src/memory/intent/boxes.rs`, gains the checks in its existing pre-write loop. No new surface, no new verb, no new key. The rule of the box verbs applies: a refusal writes nothing.

**Tech Stack:** Rust, `tokio` tests in the `boxes.rs` test module.

**Spec:** the two bugs of the phase B review, `docs/trackers/ledgers/bugs/2026-11-25-a-split-add-that-fails-on-a-key-collision-or-a-heading-with.md` (I1) and `docs/trackers/ledgers/bugs/2026-11-25-a-split-add-files-child-entries-that-are-already-over-the-entry-cap...md` (I2; `codescout box bugs show <key>` prints it). The report and the probes that reproduce both: `docs/research/data/2026-11-25-phase-b-review/`. The code under change was written by task B3 of `docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md`.

## Global Constraints

- A refusal writes nothing: after any refusal of `file_split`, the box folder holds the files it held before the call (assert it in every refusal test, with `files_in`).
- Agent-facing text follows the IRON LAW of `CLAUDE.md` (simplicity, token economy, few turns): one sentence for what is wrong, one hint for the next call. Name the headings that clash, in backticks.
- No new public item, no new field, no new box key. A private `const` and private helpers are fine.
- Commit only your own files, named one by one (`git add -- <file>`; never a directory, never `-A`), with `git commit -m '…' -- <the same files>`. End the message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Peers edit other files in this checkout at the same time; do not touch, stage or revert them.
- Run one targeted test per call: `scripts/with-slot.sh cargo test --lib <one filter>` (one filter before `--`). Do not run `./scripts/gate.sh` or `./scripts/rb.sh`.
- Format only your own files: `rustfmt --edition 2021 src/memory/intent/boxes.rs` (check `git diff --stat` shows only your insertions and deletions).

## Review Focus

- A section heading whose slug equals the slug of the index title, of another section, or of a live entry (`A-B notes` vs `A B notes`; `Cache policy` vs `Cache-policy`).
- A heading with no ASCII letter or digit (`日本語`): `naming::slug` returns `None`.
- A section that fits the cap alone and not with the `**Part of:**` line; one that fits with it exactly (the boundary).
- A box in the `Name` key style (no date prefix): the room for the index key is then smaller; the check may be conservative, never short.
- The existing tests of B3 still pass.

---

### Task 1: `file_split` checks keys and room before its first write

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`file_split`, about lines 532-643; tests module, after `an_add_over_the_cap_without_sections_is_refused_and_writes_nothing`, about line 2309)

**Interfaces:**
- Consumes: `crate::librarian::lifecycle::naming::slug(&str) -> Option<String>` and `SLUG_MAX` (60); `normalise` (same file); the test helpers of the module: `fixture()`, `make_box(&fx, key)`, `set_cap(&fx, key, cap)`, `add(&fx, key, title, body)`, `parts(n, len)`, `files_in(&fx, key)`, `read(path)`, `path_of(&answer)`, `err_text(result)`, and `box_add(&door(&fx).await, key, kind, title, body, None)`.
- Produces: no new item for other tasks.

- [ ] **Step 1: Write five failing tests** in the tests module of `boxes.rs`. Each sets a cap of 200 on a box `notes`, calls `box_add` (kind `finding`, as the neighbouring tests do) with a body of sections that the check must refuse, and asserts two things: the result is an error whose text names the heading(s) in backticks, and `files_in(&fx, "notes")` is unchanged (the readme only). Names and cases:
  - `a_split_refuses_two_sections_with_one_key_and_writes_nothing`: sections `## A-B notes` and `## A B notes`, each with a short body.
  - `a_split_refuses_a_section_that_has_the_key_of_the_index_title_and_writes_nothing`: title `Cache policy`, a section `## Cache-policy` and a second section `## Other part`.
  - `a_split_refuses_a_heading_with_no_slug_and_writes_nothing`: a first section `## First part`, then `## 日本語`. The refusal must come before the first child is written.
  - `a_split_refuses_a_section_with_the_key_of_a_live_entry_and_writes_nothing`: first `add` a small entry titled `A-B notes` (it files one entry), then add a split whose section is `## A B notes`; assert the folder holds the same files after the refusal as before it.
  - `a_split_leaves_room_for_the_part_of_line`: two parts. Part 1: a section whose text is `cap - 10` bytes, so it fits alone and not with the line; the add is refused and writes nothing. Then add again with every section `cap - 80` bytes (fits with the line for a title of a few characters) and assert that the add succeeds and that the body of every child file is at most `cap` bytes (read each `children[].path`, take the text after the frontmatter, compare `len()`).
- [ ] **Step 2: Run each new test and see it fail** for the reason of its bug (a child written, or an error that came after a write), not for a compile error. Run them one per call, filter = the test name.
- [ ] **Step 3: Implement** in `file_split`'s pre-write loop. Compute `slug(entry.title)` once and keep a list of the slugs seen. For each section, compute `slug(title)`. Refuse (before any write) when it is `None` (the heading has no letter or digit from a-z, A-Z or 0-9, so it cannot become an entry key), when it is already in the list (name the other heading that has it, or the index title), or when `live.iter().any(|e| slug(&e.title).as_deref() == Some(s))`. Keep the existing `normalise` check. Hint for each: `rename the heading, then add again`. For the room: the line that `rewrite_entry` appends is `"\n\n**Part of:** [[<index key>]]\n"`, that is a fixed `PART_OF_FIXED: usize = 20` bytes (private `const`, with a comment that says what it counts) plus the index key. The index key is at most `11 + slug(entry.title).len()` bytes (the date prefix `YYYY-MM-DD-` of a dated box; a named box is shorter, so the bound is safe). Change the section test from `text.len() > cap` to `text.len() + PART_OF_FIXED + key_bound > cap`, and make the refusal say the room: `the section `X` is N B, and with its Part of line M B, and box `K` caps an entry at C B`.
- [ ] **Step 4: Run the five tests and the existing B3 tests** and see them pass: the filter `an_add_over_the_cap` (the existing tests), then each new test by its name, one per call.
- [ ] **Step 5: Probe it** with the committed probes of the review, against the built binary of the slot (`scripts/with-slot.sh cargo build` is not needed for the tests; if you run the probes, use `target` of your slot): `docs/research/data/2026-11-25-phase-b-review/probe.sh` with `b-indexslug.txt` and `b-nonascii.txt` must now print a refusal and no `??` line in `git status`. Report what you ran; skip the probe if the binary of the slot is not built, and say so.
- [ ] **Step 6: Clippy and format** — `scripts/with-slot.sh cargo clippy --lib --all-features -- -D warnings` must be clean for your change; then `rustfmt --edition 2021 src/memory/intent/boxes.rs`.
- [ ] **Step 7: Commit** `src/memory/intent/boxes.rs` only, message `fix(box): a split add refuses a repeated key, a heading with no slug and a section with no room for its Part of line, before it writes`, with the trailer from the Global Constraints.
