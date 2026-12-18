---
anchors:
- src/librarian/lifecycle/entry.rs#revisit_due sha256:627c880324e4e3e7b11138eb8fbbfd84f648db58f1f981f88ef68a796e8e6f05
- src/librarian/lifecycle/write.rs#apply_status sha256:ea432164630db91938cf8197387c63be2954b0ad5ffa7e3570f66f4f6b3f69ef
- src/librarian/lifecycle/write.rs#update_entry sha256:f081a55d75c1744271b296351cdb352b576328cc22348533014f1677e82efeef
- src/librarian/lifecycle/table.rs#rows sha256:2c588e5cb0800667de6ca747ca27398cb1856e9e1af8baae185c744a3da0eefc
- src/librarian/tools/lifecycle_update.rs#split_extra sha256:6076b807acfb9c01772ae92d4af135f788745c3ec149770822ce8a5b9b06df8f
---

# revisit_when Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `blocked` or `deferred` entry may carry `revisit_when: <event phrase>` in place of (or next to) `revisit_by`; an entry with only the phrase falls due on a backstop date computed from its collection.

**Architecture:** One new pure function, `entry::revisit_date`, turns (`revisit_by`, `revisit_when`, `status_since`, `stale_after_days`) into the one date every reader uses; `revisit_due` keeps its signature and is fed that date. The write core threads `revisit_when` next to `revisit_by` exactly where the date is threaded today.

**Tech Stack:** Rust, `chrono::NaiveDate`, `serde_json`, rusqlite (derived catalog).

**Spec:** `docs/superpowers/specs/2026-12-18-revisit-when-design.md`

## Global Constraints

- Work in a linked worktree `.worktrees/revisit-when`; targeted tests with `scripts/with-slot.sh cargo test <filter>`; `./scripts/gate.sh` once before the merge into `experiments`.
- `revisit_when` is a reserved frontmatter key: a non-empty, single-line string; never in `EntryMeta::fields`.
- Backstop: `status_since + stale_after_days`, else `status_since + 90` days. Name the 90 `REVISIT_WHEN_BACKSTOP_DAYS` in `src/librarian/lifecycle/entry.rs`.
- With both keys, `revisit_by` decides the date.
- `RevisitPast` applies to a written `revisit_by` only.
- Agent-facing text states the current behaviour only, no history (`src/prompts/README.md`).
- Every refusal or note is one line; a flag the agent meant is read and the answer says how.

## Review Focus

1. `stale_after: <huge>d` (a hot-view test uses `u32::MAX`): `status_since + days` overflows `NaiveDate`. Expect: no panic; use `checked_add_days`, and an overflow means never due. Test in Task 1.
2. `revisit_when: "  "` or a phrase with a newline: expect the entry invalid with one problem naming `revisit_when`, not a silent empty wait. Test in Task 1.
3. `blocked` → `deferred` (both need a revisit): expect `revisit_when` kept; `blocked` → `open` or a terminal status: expect both keys removed. Test in Task 3.
4. Both keys, `revisit_by` in the past: expect due on `revisit_by`, the phrase still shown. Test in Task 2.
5. `edit` sends only `revisit_when` to an `open` entry: expect the `revisit_not_needed` refusal, as for `revisit_by`. Test in Task 3.

---

### Task 1: Read the field and compute the one revisit date

**Files:**
- Modify: `src/librarian/lifecycle/entry.rs` (`RESERVED`, `EntryMeta`, the frontmatter read near `optional_date("revisit_by")`, `validate_entry`, `EntryProblem`)
- Test: the `tests` module of `src/librarian/lifecycle/entry.rs`

**Interfaces:**
- Produces: `EntryMeta::revisit_when: Option<String>`; `pub const REVISIT_WHEN_BACKSTOP_DAYS: u32 = 90;`; `pub fn revisit_date(revisit_by: Option<NaiveDate>, revisit_when: Option<&str>, status_since: NaiveDate, stale_after_days: Option<u32>) -> Option<NaiveDate>`; a new `EntryProblem::RevisitWhenMalformed` (one-line text: `revisit_when must be one non-empty line, the event the entry waits on`). `RESERVED` grows to 10 entries.

- [ ] **Step 1: Write the failing tests**
  - `revisit_date_takes_the_written_date_then_the_backstop`: `revisit_date(Some(d("2026-12-01")), Some("x"), d("2026-11-01"), Some(30)) == Some(d("2026-12-01"))`; `revisit_date(None, Some("x"), d("2026-11-01"), Some(30)) == Some(d("2026-12-01"))`; `revisit_date(None, Some("x"), d("2026-11-01"), None) == Some(d("2027-01-30"))`; `revisit_date(None, None, d("2026-11-01"), Some(30)) == None`; `revisit_date(None, Some("x"), d("2026-11-01"), Some(u32::MAX)) == None`.
  - `a_blocked_entry_with_only_revisit_when_is_valid`: parse an entry with `status: blocked`, `revisit_when: the operator rules on X`, no `revisit_by`, in a schema where `blocked` is `StatusClass::Blocked`; `validate_entry` returns no problem; `meta.revisit_when == Some("the operator rules on X".into())`; `meta.fields` has no `revisit_when`.
  - `a_blocked_entry_with_neither_key_is_revisit_missing`: same entry without both keys → exactly `RevisitMissing`.
  - `a_blank_or_multiline_revisit_when_is_malformed`: values `"  "` and `"a\nb"` → `RevisitWhenMalformed`.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::entry::tests`
Expected: compile errors for `revisit_date` / `revisit_when` (FAIL).

- [ ] **Step 3: Implement**

Add the key to `RESERVED`, read it as a trimmed string (blank or containing `\n`/`\r` → `RevisitWhenMalformed`), and change the `RevisitMissing` condition at `entry.rs:427` to `meta.revisit_by.is_none() && meta.revisit_when.is_none()`. The `RevisitMissing` text names both keys. `revisit_date` uses `NaiveDate::checked_add_days(Days::new(n.into()))`.

- [ ] **Step 4: Run and see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::`
Expected: PASS (every `EntryMeta { .. }` literal in tests gains `revisit_when: None`).

- [ ] **Step 5: Commit** `feat(lifecycle): revisit_when, a reserved key read next to revisit_by`

### Task 2: Every reader uses the one date (hot view, check, show, ranking)

**Files:**
- Modify: `src/librarian/lifecycle/table.rs` (`EntryRow`, `rows`), `src/librarian/lifecycle/ranking.rs` (`EntryTimes::of_row`, `of_meta`), `src/librarian/lifecycle/hot_view.rs` (due test, `unclassified`, `render_markdown` for `HotReason::RevisitDue`), `src/librarian/lifecycle/checks.rs` (`Finding::RevisitDue`, its line), `src/cli/boxes/read.rs` (~1131, the `show` metadata and its due marker; the three `of_meta` calls)
- Test: `hot_view.rs` tests, `checks/tests.rs`, `ranking.rs` tests

**Interfaces:**
- Consumes: `revisit_date`, `EntryMeta::revisit_when` (Task 1).
- Produces: `EntryRow::revisit_when: Option<String>`; `EntryTimes::of_row(row: &EntryRow, stale_after_days: Option<u32>)` and `EntryTimes::of_meta(meta: &EntryMeta, stale_after_days: Option<u32>)`, whose `revisit_by` is `revisit_date(..)`; `Finding::RevisitDue { entry, revisit_by: NaiveDate, revisit_when: Option<String> }`.

- [ ] **Step 1: Write the failing tests**
  - hot view `an_entry_waiting_on_an_event_falls_due_after_stale_after`: collection `stale_after: 30d`, blocked entry `status_since: 2026-10-01`, `revisit_when: a Windows host exists`, today `2026-11-01` → hot with `HotReason::RevisitDue`, rendered line contains `revisit when: a Windows host exists (due 2026-10-31)`; today `2026-10-31` → not hot, and `unclassified == 0`.
  - hot view `with_both_keys_the_written_date_decides`: `revisit_by: 2026-10-15`, `revisit_when: x`, `stale_after: 30d`, `status_since: 2026-10-01`, today `2026-10-20` → hot; line contains `revisit when: x (due 2026-10-15)`.
  - checks `revisit_due_names_the_phrase`: the finding line is `<key> — revisit when a Windows host exists: due 2026-10-31`; an entry with only `revisit_by` keeps the line `<key> — revisit_by <date> has passed`.
  - ranking: `rank: revisit_by` orders an entry with only `revisit_when` by its backstop date.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::hot_view lifecycle::checks lifecycle::ranking`
Expected: FAIL (field and signature missing).

- [ ] **Step 3: Implement** the fields and the new `of_row`/`of_meta` parameter; in `hot_view` and `checks` feed `revisit_due` the `revisit_date(..)` value with `node.schema.stale_after_days` / `collection.schema.stale_after_days`. A written-date-only entry keeps today's text exactly. `show` prints `revisit_when` when set and the due marker from the same date.

- [ ] **Step 4: Run and see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle:: cli::boxes::read`
Expected: PASS.

- [ ] **Step 5: Commit** `feat(lifecycle): an event wait falls due on its collection's stale_after`

### Task 3: The write core threads revisit_when

**Files:**
- Modify: `src/librarian/lifecycle/write.rs` (`NewEntry`, `UpdateSpec`, `change_status`, `apply_status`, a new `apply_revisit_when`, `update_entry`, `render_entry` ~814, `revisit_not_needed_text`)
- Test: `src/librarian/lifecycle/write/tests.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces: `NewEntry::revisit_when: Option<&'a str>`; `UpdateSpec::revisit_when: Option<&'a str>`; `apply_status(fm, schema, new_status, revisit_by: Option<NaiveDate>, revisit_when: Option<&str>, today, actor)` and the same extra parameter on `change_status`; `fn apply_revisit_when(fm: &mut Frontmatter, schema: &CollectionSchema, phrase: &str) -> Result<(), Vec<WriteProblem>>`.

- [ ] **Step 1: Write the failing tests**
  - `blocking_with_only_revisit_when_writes_it`: `open` → `blocked` with `revisit_when: Some("the operator rules")`, no date → `Ok`; the text has `revisit_when: the operator rules` and no `revisit_by`.
  - `blocking_with_neither_is_revisit_missing` (today's behaviour kept).
  - `blocked_to_deferred_keeps_revisit_when`; `blocked_to_open_and_to_terminal_remove_both_keys`.
  - `revisit_when_alone_on_an_open_entry_is_revisit_not_needed`, via `update_entry` with `UpdateSpec { revisit_when: Some("x"), .. }`.
  - `update_entry_with_only_revisit_when_logs_an_edit`: a blocked entry, new phrase → one `Edited` log item naming `revisit_when`; the same phrase again → no log item.
  - `new_entry_blocked_with_revisit_when_is_valid`; `new_entry_open_with_revisit_when_is_revisit_not_needed`.
  - `revisit_when_given_as_a_field_is_reserved`: `change_fields` with `revisit_when` → `FieldReserved` (the JSON layer routes it, Task 4).

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::write`
Expected: FAIL.

- [ ] **Step 3: Implement.** In `apply_status`, the missing check becomes: no `revisit_by.or(meta.revisit_by)` and no `revisit_when.or(meta.revisit_when)`. Leaving a class that needs a revisit removes `revisit_when` where `set_date(fm, "revisit_by", None)` runs. `update_entry` gets a third arm: `(None, None, Some(phrase))` → `apply_revisit_when`, and `(None, Some(date), Some(phrase))` applies both. The `EmptyUpdate` test counts `revisit_when`. `revisit_not_needed` covers either key.

- [ ] **Step 4: Run and see them pass**

Run: `scripts/with-slot.sh cargo test --lib lifecycle::`
Expected: PASS.

- [ ] **Step 5: Commit** `feat(lifecycle): block, defer and edit take revisit_when`

### Task 4: The doc tool and `codescout box add` accept it

**Files:**
- Modify: `src/librarian/tools/lifecycle_update.rs` (`ExtraParts`, `split_extra`), `src/librarian/tools/create_lifecycle.rs` (`EntryArgs`, the split near line 100), `src/cli/boxes/write.rs` (`revisit_flag`, `add_args` ~549)
- Test: `src/librarian/tools/lifecycle_update_tests.rs`, `src/librarian/tools/create_lifecycle_tests.rs`, `src/cli/boxes/write.rs` tests

**Interfaces:**
- Consumes: Task 3 (`UpdateSpec::revisit_when`, `NewEntry::revisit_when`).
- Produces: `ExtraParts::revisit_when: Option<&'a str>`; `EntryArgs::revisit_when: Option<&'a str>`; `revisit_flag(arg) -> Option<(&'static str, Option<&str>)>` returning the key (`"revisit_by"` or `"revisit_when"`).

- [ ] **Step 1: Write the failing tests**
  - `split_extra` takes `{"revisit_when": "x"}` into `revisit_when`; a non-string value is refused with `extra.revisit_when is not text; pass the event the entry waits on`.
  - create: `{"status":"blocked","fields":{"revisit_when":"x"}}` creates the entry with the key, no `revisit_by`.
  - `a_revisit_when_flag_is_read_as_the_field_and_says_so`: `--revisit_when x`, `--revisit-when x`, `--revisit_when=x` → `fields.revisit_when == "x"`, note `read \`--revisit_when x\` as \`fields.revisit_when\``; a flag without a value → `no_value_note("--revisit_when")`.
  - `add_with_a_revisit_when_flag_files_a_blocked_entry` (mirrors `add_with_a_revisit_by_f…` at ~4042): `--status blocked --revisit_when "a Windows host exists"` → exit 0, `create["extra"]["revisit_when"] == "a Windows host exists"`.

- [ ] **Step 2: Run and see them fail**

Run: `scripts/with-slot.sh cargo test --lib librarian::tools cli::boxes::write`
Expected: FAIL.

- [ ] **Step 3: Implement** by mirroring each `revisit_by` branch; the phrase is passed as written (trimming and the one-line check live in Task 1's read).

- [ ] **Step 4: Run and see them pass** (same command). Expected: PASS.

- [ ] **Step 5: Commit** `feat(box): add, edit and the doc tool accept revisit_when`

### Task 5: The derived catalog carries the column

**Files:**
- Modify: `src/librarian/derived/schema.rs` (entries table, `SCHEMA_VERSION` 4 → 5, the drop-and-rebuild list of known older versions), `src/librarian/derived/build.rs`, `src/librarian/derived/incremental.rs`
- Test: the tests of those files

**Interfaces:**
- Consumes: `EntryMeta::revisit_when` (Task 1).
- Produces: column `revisit_when TEXT` after `revisit_by`.

- [ ] **Step 1: Write the failing tests**: a build over an entry with `revisit_when: x` stores `x` in the column; an incremental update that changes the phrase updates the row; a file at `user_version` 4 with the v4 tables is dropped and rebuilt at 5.
- [ ] **Step 2: Run and see them fail.** Run: `scripts/with-slot.sh cargo test --lib librarian::derived`. Expected: FAIL.
- [ ] **Step 3: Implement** by mirroring every `revisit_by` line of the three files.
- [ ] **Step 4: Run and see them pass** (same command). Expected: PASS.
- [ ] **Step 5: Commit** `feat(derived): entries carry revisit_when (schema 5)`

### Task 6: Agent-facing text, the bug, the gate and the merge

**Files:**
- Modify: `src/cli/boxes/templates/{residuals,adr,laws}/readme.md` and their copies under `.codescout/box/templates/`, `.codescout/harness.md`, any `box` guide text that names `revisit_by` (find with `grep -rn revisit_by src/prompts src/tools .codescout --include=*.md`), `docs/boxes/quality/bugs/2026-12-18-residuals-cannot-hold-an-open-question-and-revisit-by-takes.md` (Fix, Tests added, Resume)

- [ ] **Step 1:** Beside each `revisit_by` instruction add one clause: `or revisit_when: <the event it waits on> (due after the collection's stale_after, else 90 days)`. Copies under `.codescout/box/templates/` match their source byte for byte (`codescout box check` reports a drift).
- [ ] **Step 2:** Run `scripts/with-slot.sh cargo test --lib cli::boxes::templates prompts`. Expected: PASS (template and prompt-surface tests).
- [ ] **Step 3:** Hand mutation: replace the backstop with `stale_after_days.unwrap_or(0)`; expect `revisit_date_takes_the_written_date_then_the_backstop` to fail; restore.
- [ ] **Step 4:** `./scripts/gate.sh` (background, wake hook). Expected: FMT, CLIPPY, LEAN, DEFAULT exit 0, Python passed.
- [ ] **Step 5:** Update the bug (Fix: point 2 done with the commits; Resume: none or the leftover), commit, fast-forward `experiments`, remove the worktree and its branch, `./scripts/rb.sh`, then ask for `/mcp`.
