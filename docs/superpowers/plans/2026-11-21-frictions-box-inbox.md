---
id: ca034537efc6bc83
kind: plan
status: draft
title: 'Frictions box, inbox tier: implementation plan (plan A of the frictions box design)'
tags:
- frictions
- boxes
- plan
topic: frictions box
---

# Frictions box, inbox tier: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** turn the migrated frictions ledger into a box with an inbox tier: an agent files a friction in one call with evidence the verb attaches itself, reads recent failures while it works, and promotes a measured entry to `FR-N`.

**Architecture:** the collection `docs/trackers/ledgers/frictions/` gains the statuses `inbox` and `duplicate`, the fields `fr` and `session`, and `initial_status: inbox`. Four Python files in `.codescout/scripts/frictions/` (`note`, `recent`, `promote`, `check`) read through `codescout.doc.*` and `usage.db` (read-only) and write only through `codescout.doc.*`. The 14 Watchlist rows become inbox entries.

**Tech Stack:** Python 3 standard library (`sqlite3`, `argparse`, `json`, `re`, `importlib`), the embedded helper module `codescout` (`src/cli/py/codescout.py`), pytest.

**Spec:** `docs/superpowers/specs/2026-11-21-frictions-box-design.md` (id `99e350847a96cc16`), including its sections "Builder check" and "Amendments after approval". Plans B (usage rows for box verbs and `codescout py`) and C (the `reconnaissance` skill) are separate. Decision D5's `albert-feedback` part needs no task: its 8 `friction` entries are all terminal already (4 `known`, 4 `fixed`, read 2026-11-21).

## Global Constraints

- A verb writes only through `codescout.doc.*`: no `open` for writing, no `os.*` writes, no `subprocess`, no `shutil` (`tests/test_box_verbs_write_only_through_the_door.py` scans every `*.py` under `.codescout/scripts/`).
- A verb opens `usage.db` read-only: `sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)` (as `.codescout/scripts/residuals/measure-usage.py:332`).
- A refusal prints `NOT DONE — <reason>` on stdout and exits 2; a `codescout.CodescoutError` prints `NOT DONE — codescout failed: <e>` and exits 2 (the `main()` shape of `.codescout/scripts/albert-feedback/file.py:224`). The first line of each module docstring is the description `codescout box frictions` prints.
- `note` defaults: the last **5** failed rows, from the last **30** minutes, of the caller's root session (the part of `CLAUDE_CODE_SESSION_ID` before `/`). A row counts as failed when `outcome != 'success'`.
- Statuses: `inbox` (open), `open` (open), `fixing` (open), `fixed-verified` (terminal), `wontfix` (terminal), `not-a-friction` (terminal), `duplicate` (terminal). Fields: `severity` (enum low, med, high), `friction_kind` (the existing 11-value enum), `tool` (scalar), `fr` (scalar), `session` (scalar).
- Scrub every text a verb writes, as `albert-feedback/file.py` does: the checkout root becomes `<project>`; a path under `/home/`, `/Users/` or `/tmp/`, or a Windows drive path, is refused.
- Entries, readme and verb output are in English. Commit each task by pathspec, in separate `git add`, `git diff --cached`, `git commit -- <paths>` calls (`docs/conventions/shared-checkout-commit-sequence.md`).
- A file under `docs/trackers/` is changed through `codescout call doc` (or `codescout.doc.*` in a `codescout py` script), never by a direct write.

## Review Focus

1. A title or body holding backticks, quotes, `$` and newlines, sent as JSON on stdin, is written byte for byte (Task 2, `test_a_body_with_shell_characters_round_trips`).
2. No `usage.db` (a fresh clone): `note` still files and prints `evidence: none (no usage database at <path>)` (Task 2, `test_no_usage_db_still_files_and_says_so`).
3. A multi-line or very long `error_msg` becomes one evidence line, cut to 200 characters, newlines as spaces (Task 2, `test_a_long_multiline_error_is_one_cut_line`).
4. `promote` on a collection with no verified entry gives `FR-1` (Task 4, `test_the_first_promotion_of_an_empty_collection_is_fr_1`).
5. `recent` on a session with no failed rows prints `no failed calls in <window> for session <id>`, not an empty screen (Task 3, `test_no_failures_says_so`).

---

### Task 1: The collection schema, the entry template and the `fr` of the 16 entries

**Files:**
- Modify (through `codescout call doc`): `docs/trackers/ledgers/frictions/readme.md` (id `ecb69f8d2f1872a9`)
- Modify (through a `codescout py` script in the scratchpad): the 16 entries `docs/trackers/ledgers/frictions/2026-11-10-*.md`
- Test: `tests/test_box_frictions_schema.py`

**Interfaces:**
- Produces: readme frontmatter keys `commit: new-entries`, `key_style: dated`, `initial_status: inbox`, the statuses and fields of Global Constraints; a readme section `## Template for new entries` with the labels `**Query:**`, `**Window:**`, `**Corpus:**` and `**Recovery sample:**` (Task 4 reads these four labels); each of the 16 entries carries `fr: FR-N` equal to the token of its first heading.

- [ ] **Step 1: Write the failing test** `tests/test_box_frictions_schema.py`. It reads the readme and the entries as text (no YAML library) and asserts:
  - `test_the_readme_declares_the_inbox_tier`: the frontmatter holds `initial_status: inbox`, `commit: new-entries`, and the status lines `inbox: open` and `duplicate: terminal`, and the field names `fr:` and `session:` under `fields:`.
  - `test_the_template_names_the_four_evidence_labels`: the section after `## Template for new entries` contains `**Query:**`, `**Window:**`, `**Corpus:**`, `**Recovery sample:**`.
  - `test_every_entry_fr_matches_its_first_heading`: for each `2026-11-10-*.md`, the `fr:` frontmatter value equals the `FR-N` of its first `## FR-N — ` heading, and the 16 values are `FR-1` to `FR-16`, each once.
- [ ] **Step 2: Run it.** `python3 -m pytest tests/test_box_frictions_schema.py -q` → 3 failed.
- [ ] **Step 3: Update the readme frontmatter** with one `codescout call doc` update on `ecb69f8d2f1872a9`: `patch.extra` sets `commit`, `key_style`, `initial_status`, and the whole `statuses` and `fields` maps (`merge_extra` replaces each top-level key whole, `src/librarian/tools/update.rs:133`). In the same patch, `body_edits` replaces the empty `## Template for new entries` section with a template: a line `**Observed:**`, then the four labels, each followed by a one-line instruction taken from the readme's "Rules for entries" 1 and 2, and a line saying that `Recovery sample:` takes at least five `- ` lines.
- [ ] **Step 4: Set `fr` on the 16 entries** with a `codescout py` script in the scratchpad: for each entry, read the `FR-N` of its first heading and call `codescout.doc.update(id=<key>, patch={"extra": {"fr": "FR-N"}})`; then read it back with `codescout.doc.get(id=<key>)` and stop with an error if `fr` is absent (an entry update may route frontmatter through `update_entry`; if the field does not land, report it and do not work around it).
- [ ] **Step 5: Check the box loads.** `codescout box frictions` prints the readme with no load error, and `codescout box frictions check` exits 0.
- [ ] **Step 6: Run the test.** `python3 -m pytest tests/test_box_frictions_schema.py -q` → 3 passed.
- [ ] **Step 7: Commit** the readme, the 16 entries and the test by pathspec.

### Task 2: `note`, the inbox verb

**Files:**
- Create: `.codescout/scripts/frictions/note.py`
- Test: `tests/test_box_frictions_note.py`

**Interfaces:**
- Consumes: Task 1's statuses and fields; `codescout.doc.create`, `codescout.doc.find_iter`, `codescout.box.key()`, `codescout.box.dir()`.
- Produces (importable by path from `recent.py`):
  - `usage_db_path(root: str) -> pathlib.Path`: `<root>/.codescout/usage.db`, except when `<root>/.git` is a file `gitdir: <main>/.git/worktrees/<name>`, then `<main>/.codescout/usage.db`.
  - `root_session(value: str | None) -> str | None`: the part before `/`; `None` for empty or absent.
  - `failed_rows(conn, session: str | None, since: str, limit: int | None) -> list[dict]`: keys `id`, `tool_name`, `err_family`, `called_at`, `error_msg`, `cc_session_id`; `outcome != 'success'` and `called_at >= since`; when `session` is given, `cc_session_id = session OR cc_session_id LIKE session || '/%'`; newest first; `error_msg` cut by `one_line`.
  - `one_line(text: str | None, width: int = 200) -> str`: whitespace runs to one space, cut to `width` characters.
  - `scrub(text: str, root: str) -> str` (raises `Refusal`), `Refusal(Exception)`.
  - `evidence_block(rows: list[dict]) -> str`: `## Evidence (auto)` then one line per row: `- row <id> · <tool_name> · <err_family or "-"> · <called_at> · <error_msg>`. `recent` matches `row (\d+)` in entry bodies.
- Arguments: JSON object on stdin, or `--title`, `--tool`, `--body`, `--kind` (default `other`), `--severity` (default `low`), and always `--db <path>`, `--minutes 30`, `--rows 5`, `--no-evidence`.
- Output, one item per line: the new key; `evidence: <n> rows from session <id>` or `evidence: none (<reason>)`; `candidates: none` or `candidates:` followed by up to three `- <path>: <title>` lines (open bugs and frictions sharing words with the title, as `candidates()` of `albert-feedback/file.py`, searching `codescout.box.dir()` and `docs/issues/`).

- [ ] **Step 1: Write the failing tests** in `tests/test_box_frictions_note.py`, with the `FakeCodescout`/`world`/`run` fixture shape of `tests/test_box_albert_feedback_file.py` (its `find_iter` returns only rows whose `abs_path` holds the folder named in `filter.rel_path.contains`) and a `usage.db` built in `tmp_path` with the `tool_calls` columns above:
  - `test_note_files_an_inbox_entry_with_the_tool_and_session`: one `doc.create` with `collection="frictions"`, `kind="friction"`, `extra` holding `tool`, `friction_kind`, `severity` and `session`; no `status` argument (the readme's `initial_status` sets `inbox`).
  - `test_only_failed_rows_of_the_callers_root_session_are_attached`: rows of the session, of `<session>/agent-1`, of another session, a success, and one 31 minutes old; the body cites exactly the two failed in-window rows of the session and its subagent, newest first.
  - `test_at_most_five_rows_are_attached`.
  - `test_no_session_id_still_files_and_says_so`: `evidence: none (no session id)`.
  - `test_no_usage_db_still_files_and_says_so`.
  - `test_no_evidence_flag_reads_no_database` (a `--db` pointing at a missing file is not opened).
  - `test_a_long_multiline_error_is_one_cut_line`.
  - `test_title_body_and_attached_error_text_are_scrubbed`: the root becomes `<project>` in all three; a `/home/` path in the title is refused and nothing is created.
  - `test_a_body_with_shell_characters_round_trips`.
  - `test_a_missing_title_or_tool_is_refused_and_nothing_is_created`: exit 2, `NOT DONE — ` first.
  - `test_a_live_entry_with_the_same_title_is_refused`.
  - `test_candidates_include_frictions_and_open_bugs`.
  - `test_usage_db_in_a_linked_worktree_is_the_main_checkouts`.
  - `test_the_module_docstring_first_line_is_the_box_description`.
- [ ] **Step 2: Run them.** `python3 -m pytest tests/test_box_frictions_note.py -q` → all fail (no module).
- [ ] **Step 3: Implement `note.py`** with the interfaces above and `main() -> int`.
- [ ] **Step 4: Run them, then the scanner.** `python3 -m pytest tests/test_box_frictions_note.py tests/test_box_verbs_write_only_through_the_door.py -q` → all pass.
- [ ] **Step 5: Run it once for real** with `--no-evidence` and a throwaway title, read the created entry, then delete it with `codescout call doc '{"action":"delete","id":"<key>"}'`; record in the commit message that the live run worked. (The box commits the entry it creates; if it did, revert that commit with `git revert --no-edit <sha>` instead of deleting.)
- [ ] **Step 6: Commit** `note.py` and the test by pathspec.

### Task 3: `recent`, the read-only view

**Files:**
- Create: `.codescout/scripts/frictions/recent.py`
- Test: `tests/test_box_frictions_recent.py`

**Interfaces:**
- Consumes: from `note.py`, loaded with `importlib.util.spec_from_file_location("frictions_note", Path(__file__).with_name("note.py"))`: `usage_db_path`, `root_session`, `failed_rows`, `one_line`, `Refusal`.
- Arguments: `--since <UTC 'YYYY-MM-DD HH:MM:SS'>` (default: now minus 60 minutes), `--all-sessions`, `--db <path>`.
- Output: a header `failed calls since <since> for session <id>` (or `for all sessions`); one line per `(tool_name, err_family)` group, most rows first: `<count> <tool_name> <err_family or "-"> rows <ids, newest first, at most 5>`; a section `runs:` listing each S-A run as `<root session> rows <first id>..<last id> (<n> failures)`; a row id cited by an entry body (`row <id>`) is followed by ` [cited: <entry key>]`. No failed row: `no failed calls in <window> for session <id>`.
- An S-A run: two or more failed rows of one root session with no successful row of that root session between them, ordered by `id`.

- [ ] **Step 1: Write the failing tests:** `test_recent_groups_failed_rows_by_tool_and_family`, `test_an_s_a_run_is_two_or_more_failures_with_no_success_between` (a success between two failures splits the run), `test_runs_group_by_root_session_so_a_door_row_joins_its_session` (a `call:doc` row with the bare session id and an MCP row with `<session>/agent-1` form one run), `test_a_row_cited_by_an_entry_is_marked`, `test_all_sessions_widens_past_the_callers_session`, `test_no_failures_says_so`, `test_recent_creates_nothing` (no `doc.create`, no `doc.update` call on the fake).
- [ ] **Step 2: Run them.** `python3 -m pytest tests/test_box_frictions_recent.py -q` → all fail.
- [ ] **Step 3: Implement `recent.py`**, `main() -> int`.
- [ ] **Step 4: Run them and the scanner** → pass. Run `codescout box frictions recent` once for real and check that the header names this session.
- [ ] **Step 5: Commit** by pathspec.

### Task 4: `promote`, inbox to verified

**Files:**
- Create: `.codescout/scripts/frictions/promote.py`
- Test: `tests/test_box_frictions_promote.py`

**Interfaces:**
- Consumes: Task 1's four labels and `fr` field; `codescout.doc.get(id=..., full=True)`, `codescout.doc.find_iter`, `codescout.doc.update`.
- Produces: `next_fr(entries: list[dict]) -> str` (one more than the highest `FR-N` found in any entry's `fr` field or first heading; `FR-1` when none) and `missing_parts(body: str) -> list[str]` (the absent labels among the four, plus `"five recovery lines"` when fewer than five `- ` lines follow `**Recovery sample:**` before the next blank-line-separated label or heading).
- Behaviour: argument `<key>`. Refuse unless the entry's status is `inbox`. Refuse with every missing part named. Otherwise one `doc.update` with `patch.status = "open"`, `patch.extra = {"fr": N}` and `patch.body` = `## <N> — <title>\n\n` + the old body. Then read the collection again: if another entry holds the same `fr`, update this one to the next number and its heading with it (at most 3 tries, then refuse naming both entries). Print the key, the `FR-N`, the repo-relative path, and the two commands to commit it: `git add -- <path>` and `git commit -m "docs(frictions): <key> is <FR-N>" -- <path>`. It does not commit (spec, "Amendments after approval").

- [ ] **Step 1: Write the failing tests:** `test_promote_gives_the_next_fr_and_writes_the_heading`, `test_the_first_promotion_of_an_empty_collection_is_fr_1`, `test_promote_refuses_a_body_without_the_evidence_parts_and_names_each_missing_part`, `test_four_recovery_lines_are_not_enough`, `test_promote_refuses_an_entry_that_is_not_inbox`, `test_two_sequential_promotions_get_different_numbers`, `test_a_number_taken_between_read_and_write_is_bumped` (the fake's `find_iter` returns a second entry with the same `fr` after the first update), `test_promote_prints_the_pathspec_commit_and_does_not_commit`.
- [ ] **Step 2: Run them** → fail.
- [ ] **Step 3: Implement `promote.py`**, `main() -> int`.
- [ ] **Step 4: Run them and the scanner** → pass.
- [ ] **Step 5: Commit** by pathspec.

### Task 5: `check.py`, the collection's own findings

**Files:**
- Create: `.codescout/scripts/frictions/check.py`
- Test: `tests/test_box_frictions_check.py`

**Interfaces:**
- `codescout box frictions check` reports the collection findings, then runs this script; its exit code passes through (`.codescout/harness.md`, "Commit, check"): 0 nothing found, 1 findings.
- Findings, one line each: an `FR-N` held by two entries (field or heading); an entry whose `fr` field and first-heading token differ; an entry with status `open`, `fixing` or `fixed-verified` and no `FR-N`.

- [ ] **Step 1: Write the failing tests:** `test_two_entries_with_one_fr_are_a_finding`, `test_an_fr_field_that_disagrees_with_the_heading_is_a_finding`, `test_a_verified_status_without_fr_is_a_finding`, `test_an_inbox_entry_without_fr_is_clean`, `test_a_clean_collection_exits_0`.
- [ ] **Step 2: Run them** → fail.
- [ ] **Step 3: Implement `check.py`.**
- [ ] **Step 4: Run them, the scanner, and `codescout box frictions check` on the real collection** → pass, exit 0.
- [ ] **Step 5: Commit** by pathspec.

### Task 6: The Watchlist becomes inbox entries

**Files:**
- Create: 14 entries in `docs/trackers/ledgers/frictions/` (through `codescout box frictions note`)
- Modify: `docs/trackers/ledgers/frictions/readme.md` (through `codescout call doc`)

- [ ] **Step 1: File one inbox entry per row** of the readme table under `## Watchlist — single observations and unproven cases` (14 rows), each with `codescout box frictions note --no-evidence` and JSON on stdin: `title` = the Item cell, `tool` = the Tool cell (first tool when several), `body` = `**Observed:** ` + the Evidence cell, a blank line, `**Why it waits:** ` + the cell of that name, a blank line, `Source: the Watchlist of the frictions ledger, moved on <date>.` Keep `[[frictions:FR-N]]` citations as they are. Each run commits its entry.
- [ ] **Step 2: Check.** `codescout box frictions` lists them in the hot view as `inbox`; `codescout box frictions check` exits 0.
- [ ] **Step 3: Replace the Watchlist section** with one `codescout call doc` update: `body_edits` `replace` on that heading, the new body one paragraph: single observations now live as `inbox` entries of this collection; `codescout box frictions recent` and the hot view show them.
- [ ] **Step 4: Commit** the readme by pathspec.

### Task 7: Teaching

**Files:**
- Modify (through `codescout call doc`): `docs/trackers/ledgers/frictions/readme.md`: a `## Verbs` section and a `## Statuses` section in the style of `codescout box horizon`
- Modify: `.codescout/system-prompt.md`: one line
- Test: the prompt surface tests (`src/prompts/`)

- [ ] **Step 1: Add the readme sections.** `## Statuses`: one line per status of Global Constraints, saying that `note` files `inbox`, `promote` moves to `open` with an `FR-N`, and `memory(action="close", box="frictions", status="duplicate")` closes a duplicate with the other key as the reason. `## Verbs`: one line each for `note`, `recent`, `promote`, with the command form.
- [ ] **Step 2: Add one line to `.codescout/system-prompt.md`**, current state only (`CLAUDE.md` § Prompt Surface Consistency): when a codescout tool, verb or hook costs you calls, run `codescout box frictions note` with a title and the tool; it attaches your session's failed calls.
- [ ] **Step 3: Run the prompt tests.** `scripts/with-slot.sh cargo test --lib prompts` → pass (the surface caps of `src/prompts/README.md`); if a cap is exceeded, shorten the line, do not raise the cap.
- [ ] **Step 4: Run the gate.** `./scripts/gate.sh` in the background, wait for the wake; all lanes exit 0.
- [ ] **Step 5: Commit** by pathspec.
