# Cutover: Missing Entry Fields into Existing Sections — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout cutover` writes the params fields that an existing entry section does not hold into a `params-entry` block inside that section, so `codescout trackers apply` no longer drops them.

**Architecture:** One change in `src/librarian/cutover/entries.rs`. The defined-entry branch of `recover_params_entries` (today: `already_exported` or `skipped`, never a write) gains a write path. It reuses the block format and fence rule of the recovered-section path, and adds its own fence-state check at the insertion point, because the read-back alone cannot see an insert inside a user's open fence (review [[test-escape-hardening:I-3]]). The rule that decides whether a field is "held" gets two small corrections first, so the blocks carry real gaps and fewer duplicates.

**Tech Stack:** Rust, `serde_json`, the existing cutover, `link_scan` and `util::markdown_fence` helpers. No new dependency.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (approved v5), § Cutover step 1 and § The store boundary. Plan D: `docs/superpowers/plans/2026-11-14-artifact-identity-plan-d-cutover-tool.md` (D-R2, D-R8, D-R9, D-R10, D-R13, D-R23). Evidence: research doc `9128c351f4a8bc46` (`docs/research/2026-11-16-cutover-dry-run-on-the-live-catalog.md`) § Freeze cost and § Missing fields; session log `abff63149e3c24e8` F-31. Plan review: `.superpowers/sdd/2026-11-17-cutover-fields-into-existing-sections/plan-review.md` (I-1..I-7, M-1..M-10; this revision applies all of them).

## Rulings

- **P-1 (operator, 2026-11-17).** The export scope widens. The spec's step 1 lists "params entries without markdown"; Plan D's D-R23 made a defined entry with fields its text lacks `skipped`. This plan writes those fields. Reach, measured on the live catalog at `76ee35810` with the normal freeze: the base run has 122 `skipped` defined entries; the 524 field values that occur nowhere in their file split into about 91 in trackers this plan reaches (`fable-tuning-tasks` 35, `system-retrospective-improvements` 30, `tracker-management-redesign-2026-11-24` 14, `codex-pilot-checks-2026-10-13` 12) and about 433 in frozen trackers that it does not reach (see P-5). `trackers apply` drops a source's `skipped` and `unrecoverable` facts when it deletes the source (`src/cli/trackers.rs`, `CatalogCheck::dropped`). Cost if wrong: a fenced block in some sections, which an editor can delete.
- **P-2.** The block holds only the fields that the held rule (after Task 1) finds missing, as one JSON object with sorted keys, under the info string `params-entry` (`ENTRY_INFO`) and a fence from `fence_for`: the format of a recovered section's block. Only `entries.rs` parses a `params-entry` block (`grep '"params-entry"' src`), so the derived catalog and `trackers apply` never read its values: they are preserved text, `status` included. Old citation forms inside the block are stored verbatim and never rewritten or reported, because a fenced block yields no citation finding (`link_scan/extract.rs:527`, `cutover/rewrite.rs:1489-1501`); a recovered section's block behaves the same.
- **P-3.** A field is held in two more cases. (a) On a prose line, the key matches case-insensitively, and the value must then occur as a whole token (`holds_token` boundaries), never as a substring, so `open` is not held by `reopened` (review M-2). The case-sensitive substring rule for an exact-case key stays as it is. (b) The `title` field is held when the title part of the entry's own heading (the text after `<TOKEN> — `) equals `one_line(title)` (review M-3). Why: `**Status:** open` does not hold `status` today, and a title lives in the heading, which the rule skips; on the live catalog up to 244 `status` and 113 `title` fields are in the file in another shape. Cost if wrong: a field counted held that a block would have carried.
- **P-4.** A section whose text holds a `params-entry` opener line (a fence of three or more backticks whose info string is `params-entry`) is not changed, whether or not its block parses (review M-4): its entry stays `skipped` with today's reason. Why: `block_and_prose` uses only the first block that parses, so a second block could be ignored, and a merge would edit committed bytes. Expected count today: 0; Task 3 measures it.
- **P-5 (operator, 2026-11-17).** A frozen file stays frozen: repairs of code that names trackers come after the migration. Nothing in `code_refs.rs` changes. Consequence, stated and not hidden: the about 433 absent fields in frozen trackers stay `unrecoverable` and `trackers apply` drops them, because `apply` refuses only a source whose code mention is classed `reader` (`trackers.rs:1301-1318`, `MentionClass` in `tracker_migration/mapping.rs`) while the cutover freezes on any mention (`CodeRefs::frozen`). The cutover can run again after `build` (delete `.codescout/derived.db`, then run `export` again: D-R8, `src/cli/cutover.rs`); the point of no return is `trackers apply`, which deletes a source together with its skipped and unrecoverable facts (review of Task 3, [[test-escape-hardening:I-4]]). The operator may still save them by repairing those code mentions before the window; the manual says so.
- **P-6.** Placement: the block goes before the first heading line that follows the entry's heading line inside the entry's first owned run, outside fences; when no such heading exists, at the end of that run (review [[test-escape-hardening:I-5]]). Every record boundary the tracker splitter can draw is a heading, so the block stays inside the entry's record for any mapping and never lands under `## Events` or `## Relations`. Blank lines: the block goes after the run's last non-blank line, with exactly one blank line before it and one after it (review M-5). Existing lines keep their bytes, so `rewrite_added` reads only the block as added. Line ends are `\n`, as in `insert_section`, also in a CRLF file (review M-10). Before the insert, the fence state at the insertion line is computed with `crate::util::markdown_fence::FenceState`; inside a fence nothing is written and the entry is `unrecoverable` with `REASON_FIELDS_UNREADABLE` (review [[test-escape-hardening:I-3]]). After the insert, the text is read back with `section_texts` and `missing_fields`; when the entry still lacks a field, the text is not changed and the entry is `unrecoverable` with the same reason.
- **P-7 (mine).** `trackers apply` derives a closed entry's `closed` date from the newest `git blame` date of its lines when the record states no closed date (`tracker_migration/dates.rs:140-155`). The block's lines carry the export commit's date, so such an entry migrates with `closed` = the cutover date (review [[test-escape-hardening:I-4]]). Accepted, not fixed here: the cutover's citation rewrites already move the blame of the lines they touch, and a fix belongs in `tracker_migration`, outside this plan's file. Task 3 counts the affected entries. Cost if wrong: wrong `closed` dates on those entries; a later `line_blame` change that skips `params-entry` lines would restore them before the migration.

## Global Constraints

- The input is `HEAD`; a plan is a function of (`HEAD`, old catalog) (D-R10).
- Idempotence by content (D-R2): after `export` and a commit, a second `cutover plan` writes nothing for these entries; they report `already exported`.
- Text an export step adds passes through the same `rewrite` call as a recovered section (D-R9 final-wave rule); its citation items, if any, follow the entry's item.
- The 38-entry recovered-section path (`REASON_ENTRY_RECOVERED`) does not change its output.
- `entry_high_water_<P>` does not change for a defined entry.
- New reason constants are `pub`, like the other reason constants (`entries.rs:27-41`).
- Manual page `docs/manual/src/concepts/artifact-cutover.md` states the new behaviour; agent-facing text states the current situation only.
- Gate: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` green on the branch tip.

## Review Focus

1. A defined entry whose heading is followed at once by a nested child entry (`## R-1 — p` then `### R-2 — c`, no own prose): the block goes between them, [[reconnaissance-patterns-archived-entries:R-2]] keeps its section, and the tracker splitter puts the block in [[reconnaissance-patterns:R-1]]'s record.
2. An entry section that ends the file with no trailing newline: the last line keeps its bytes.
3. A field value that holds a run of backticks: the fence is longer than the run.
4. A token that the text defines twice: the block goes into the first definition, and the read-back passes.
5. An insertion point inside a user's unclosed code fence: nothing is written, the entry is `unrecoverable`, and a second plan is a fixed point.

---

### Task 1: Correct the held rule

**Files:**
- Modify: `src/librarian/cutover/entries.rs` (`line_says` L233-239, `missing_fields` L245-258)
- Test: `src/librarian/cutover/entries.rs` `mod tests`

**Interfaces:**
- Produces: `fn missing_fields(entry: &Map<String, Value>, section: &str) -> Vec<String>`, same signature, P-3 rule. Task 2 calls it before and after the insert.

- [ ] **Step 1: Write the tests as unit tests of `missing_fields`** (review [[test-escape-hardening:I-1]]), and convert the helper `field_reasons` (`entries.rs:897-902`) to call `missing_fields` directly instead of `recover`, so `a_number_is_not_found_in_the_heading_or_the_stamp` and `a_field_is_present_as_a_prose_line_naming_key_and_value_or_as_its_block_entry` keep their meaning after Task 2. New tests:
  - `a_bold_label_holds_its_field_whatever_the_case_of_the_key`: section `## F-1 — t\n\n**Status:** open\n`, entry `{"id":"F-1","status":"open"}` → `missing_fields` is empty.
  - `a_case_insensitive_key_needs_the_value_as_a_whole_token`: section `## F-1 — t\n\n**Status:** reopened\n`, entry `{"id":"F-1","status":"open"}` → `["status"]`.
  - `the_value_match_stays_case_sensitive`: section with `**Status:** open`, entry `status: "Open"` → `["status"]`. This test passes before the change too; it guards against lowercasing the value (review M-1).
  - `the_heading_title_part_holds_the_title`: section `## F-1 — Second try\n\nbody\n`, entry `title: "Second try"` → empty; entry `title: "Second"` → `["title"]`.
- [ ] **Step 2: Run them; expect the first, second and fourth to fail.** `scripts/with-slot.sh cargo test --lib -- librarian::cutover::entries`
- [ ] **Step 3: Implement P-3** in `line_says` and `missing_fields`.
- [ ] **Step 4: Run the module tests; expect all to pass.**
- [ ] **Step 5: Commit** `entries.rs` alone: `fix(cutover): a bold label holds its field whatever the key's case, and the heading holds the title (P-3)`.

### Task 2: Write the missing fields into the entry's section

**Files:**
- Modify: `src/librarian/cutover/entries.rs` (`recover_params_entries` L339-460; new constants beside `REASON_ENTRY_RECOVERED`; new helper)
- Modify: `src/librarian/cutover/plan.rs` (doc comment of `texts_with_entries`, L466-476: a fields block defines no token, so its invariant still holds; review M-7)
- Test: `src/librarian/cutover/entries.rs` `mod tests`; `src/librarian/cutover/plan.rs` tests (beside `a_ledger_with_an_entry_and_a_shape_changes_once_and_gains_one_sidecar`, L2339); `tests/cli_cutover.rs`

**Interfaces:**
- Consumes: `missing_fields` (Task 1), `section_texts`, `fence_for`, `entry_sections` (`src/librarian/tools/link_scan/extract.rs`; fields `id`, `heading_line`, `end_line`, 1-indexed), `FenceState` (`src/util/markdown_fence.rs`).
- Produces:
  - `pub const REASON_FIELDS_RECOVERED: &str = "missing fields written to the entry's params-entry block";`
  - `pub const REASON_FIELDS_UNREADABLE: &str = "the fields block would not read back as the entry's";`
  - `fn insert_fields_block(doc: &str, token: &str, block: &str) -> Option<String>`: `None` when the text defines no section for `token` or the insertion line is inside a fence.

- [ ] **Step 1: Change the expectations of the existing tests that Task 2 makes wrong** (review [[test-escape-hardening:I-1]]):
  - `a_defined_entry_names_the_fields_its_text_lacks` (L686-714): the `severity` case becomes `Moved` with `REASON_FIELDS_RECOVERED`, and the output is the input plus the block; the `held` case stays `AlreadyExported` with the text unchanged; the multi-field case asserts the block `{"alpha":3,"id2":"body one","zeta":"z1"}`.
  - `a_nested_entry_owns_its_lines` (L659-670): F-1 becomes `Moved`, with the block between F-1's heading run and F-2's heading.
- [ ] **Step 2: Write the new failing tests.** For each, assert that the output with the inserted block's lines removed equals the input byte for byte (review M-6).
  - `a_defined_entry_gets_its_missing_fields_in_a_block`: F-1 with body `body one`; entry `{"id":"F-1","next":"ship it","severity":"high"}` → `Moved`, `REASON_FIELDS_RECOVERED`, detail `F-1`; F-1's section holds `` ```params-entry\n{"next":"ship it","severity":"high"}\n``` ``.
  - `only_the_missing_fields_go_into_the_block`: `severity: high` in the prose → the block is `{"next":"x"}`.
  - `a_second_recovery_adds_nothing`: `recover` over the first output → text unchanged, `AlreadyExported`.
  - `a_section_with_a_params_entry_opener_is_left_alone`: two cases, a parsing block `{"a":1}` and a block whose JSON does not parse; entry `{"id":"F-1","b":2}` → text unchanged, `Skipped`, reason `entry exists; fields not in text: b` (P-4).
  - `the_block_goes_before_a_nested_child_entry` (Review Focus 1): `## F-1 — p\n### F-2 — c\nchild\n`, F-1 params `{"next":"x"}` → exact output bytes `## F-1 — p\n\n```params-entry\n{"next":"x"}\n```\n\n### F-2 — c\nchild\n`; then `tracker_migration::records::split_source(out, &SourceKind::File, &[])` and `expected_body` put the block's lines in F-1's record (review [[test-escape-hardening:I-5]]).
  - `the_block_goes_before_a_non_entry_heading_inside_the_entry`: `## F-1 — p\nprose\n### Notes\nmore\n` → the block lies between `prose` and `### Notes`.
  - `the_last_section_without_a_trailing_newline_keeps_its_bytes` (Review Focus 2).
  - `a_field_with_backticks_gets_a_longer_fence_in_a_defined_section` (Review Focus 3).
  - `a_token_defined_twice_gets_one_block` (Review Focus 4): one block, in the first definition; `Moved`.
  - `an_insertion_point_inside_an_unclosed_fence_writes_nothing` (Review Focus 5, review [[test-escape-hardening:I-3]]): the fixture of `an_entry_whose_section_would_land_in_an_unclosed_fence_is_unrecoverable` with F-1 defined before the unclosed fence and given a missing field → text unchanged, `Unrecoverable`, `REASON_FIELDS_UNREADABLE`; `recover` over the output gives the same.
  - `the_mark_does_not_move_for_a_defined_entry` (review [[test-escape-hardening:I-7]]): frontmatter `entry_high_water_F: 1`, the body defines `F-5`, F-5 has a missing field → the mark stays `1`.
  - Plan level, in `plan.rs` (review [[test-escape-hardening:I-2]]): a ledger whose defined entry lacks a field and whose prose holds an old citation form that the real rewrite changes (as in `rows_of_a_renamed_document_follow_it_after_the_commit`, L1902). `plan_of_files` → the block is written; a second `plan_of_files` over the new text writes nothing, and the entry is `AlreadyExported`.
  - End to end, in `tests/cli_cutover.rs` (ledger row near L197): add a defined entry with a missing field, so the plan → export → commit → plan run covers the new path and its tally.
- [ ] **Step 3: Run them; expect failures.** `scripts/with-slot.sh cargo test -- cutover`
- [ ] **Step 4: Implement.** In the defined-entry branch: `missing` empty → `AlreadyExported`; the section holds a `params-entry` opener → `Skipped` with today's reason (P-4); otherwise build the JSON of the missing keys (sorted, `BTreeMap`), call `insert_fields_block` (P-6), pass `(doc, inserted)` through `rewrite`, read back with `section_texts` + `missing_fields`, and either keep `doc`/`sections` and push `Moved` plus any cites, or push `Unrecoverable` with `REASON_FIELDS_UNREADABLE` and keep the old `doc`. Do not add the entry to `marks`. Update the doc comment of `recover_params_entries` and of `texts_with_entries`.
- [ ] **Step 5: Run the cutover tests; expect all to pass,** including the unchanged recovered-section tests.
- [ ] **Step 6: Commit** the touched files by pathspec: `feat(cutover): write the fields a defined entry's section lacks into a params-entry block (P-1, P-2, P-4, P-6)`.

### Task 3: Manual, plan amendment, measurement, gate

**Files:**
- Modify: `docs/manual/src/concepts/artifact-cutover.md` (§ Reading the report)
- Modify: `docs/superpowers/plans/2026-11-14-artifact-identity-plan-d-cutover-tool.md` (one line under D-R23: "Amended by `docs/superpowers/plans/2026-11-17-cutover-fields-into-existing-sections.md` P-1"; review M-9)
- Modify: research doc `9128c351f4a8bc46` and session log `abff63149e3c24e8` F-31 (via `doc(update, body_edits)`)

- [ ] **Step 1: Manual.** In § Reading the report:
  - the `params_entry` row says: `moved` writes a section for an entry the text does not define, or a `params-entry` block with the fields a defined entry's section lacks;
  - create a list of `params_entry` reasons (none exists today): `section recovered from params`, `missing fields written to the entry's params-entry block`, `the fields block would not read back as the entry's`, `entry exists; fields not in text: …` (the section already holds a `params-entry` block), `entry id is not a token`;
  - say that the block's values, `status` included, are inert: the derived catalog and `trackers apply` never read them, and old citation forms in them are not rewritten;
  - say that `## Rewrites` does not list block inserts and `## Files` shows them;
  - say that the fields of an entry in a frozen file stay `unrecoverable` and that `trackers apply` drops them; to keep them, repair the code that names the file before `export`.
- [ ] **Step 2: Dry run on the snapshot.** Build the branch's release binary with `scripts/with-slot.sh` and copy it out in the same command. From the main checkout, run `cutover plan --old-db /dev/shm/cutover-dryrun-20261116/catalog.db` (take a fresh `sqlite3 -readonly <catalog.db> ".backup <copy>"` first if that snapshot is gone). Expected against `plan-report-76ee35810-base.md`: only the `params_entry` row changes (review M-8); its `skipped` drops from 122 to the P-4 count (expected 0); the frozen 419 stay `unrecoverable`. Any change in another class is a bug. Save the report in `.superpowers/sdd/2026-11-16-cutover-dry-run/`.
- [ ] **Step 3: Measure** with the probe `.superpowers/sdd/2026-11-16-cutover-dry-run/missing_fields_probe.py` (adapt it to the P-3 rule): the P-4 count; the `status`/`title` duplicates P-3 removed; how many of the about 91 reachable absent fields the blocks now carry; the about 433 that stay in frozen trackers (P-5); and the P-7 count, which is the `Moved` defined entries whose status is terminal and whose record states no closed date.
- [ ] **Step 4: Record** these numbers in the research doc and in F-31.
- [ ] **Step 5: Gate.** `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` on the branch tip, green on every lane.
- [ ] **Step 6: Commit** the manual and the Plan D line by pathspec: `docs(cutover): the params_entry class also fills a defined entry's missing fields`.
