---
id: '53d2dd76a8fd1b74'
kind: plan
status: done
title: 'Frictions box, albert-feedback reader: implementation plan (plan D of the frictions box design)'
tags:
- frictions
- boxes
- plan
topic: frictions box
---

# Frictions box, albert-feedback reader: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** after the frictions migration, `codescout box albert-feedback file` lists friction duplicates from the migrated collection only, and a `known` entry cites a friction by its entry key.

**Architecture:** two small changes. The reader in `.codescout/scripts/albert-feedback/file.py` stops searching the old folder `docs/trackers/frictions/`, which now holds only evidence files. The ledger rules and the two `known` entries that cite an evidence file cite `[[<entry key>]]` instead.

**Tech Stack:** Python 3 standard library, the embedded helper module `codescout` (`src/cli/py/codescout.py`), pytest.

**Spec:** `docs/superpowers/specs/2026-11-21-frictions-box-design.md` (id `99e350847a96cc16`), § 6 and decisions D5 and D8, including "Amendments after approval". This is the part of the design that plans A (`2026-11-21-frictions-box-inbox.md`) and B (`2026-11-21-frictions-box-usage-rows.md`) do not cover. Plan C (the `reconnaissance` skill) shipped as commit `13f29b4` in `claude-plugins`; it has no written plan.

## Global Constraints

- A verb writes only through `codescout.doc.*`: no `open` for writing, no `subprocess`, no `shutil` (`tests/test_box_verbs_write_only_through_the_door.py` scans every `*.py` under `.codescout/scripts/`).
- A file under `docs/trackers/` changes through `codescout call doc` (or `codescout.doc.*` in a `codescout py` script), never by a direct write. Put the JSON in single quotes and a body after `--text <field> -` with a quoted heredoc delimiter.
- The shared checkout holds many unrelated modified files (measured 2026-11-21 with `git status --short`). Commit each task by pathspec, in separate `git add`, `git diff --cached` and `git commit -- <paths>` calls (`docs/conventions/shared-checkout-commit-sequence.md`).
- Received batch material under `docs/trackers/albert-feedback/` is not edited. Ledger entries under `docs/trackers/ledgers/albert-feedback/` may be.
- Bug `84b8087754e20965` stays unarchived: the design cites its id.

## Review Focus

1. A title that shares words only with an evidence file in `docs/trackers/frictions/` lists no candidate from that folder (Task 1, `test_an_evidence_file_in_the_old_folder_is_not_a_candidate`).
2. The collection readme `docs/boxes/quality/frictions/readme.md` is still no candidate (existing `test_the_readme_row_among_the_frictions_is_ignored` must stay green).
3. A `known` entry never cites the old folder, and each `[[key]]` it cites names an existing friction entry (Task 2, two tests).
4. Entries that are not `known` keep their "Albert searched `docs/trackers/frictions/`" history untouched (Task 2: the diff holds only the files named in the task).

---

### Task 1: The reader searches the migrated collection only

**Files:**
- Modify: `.codescout/scripts/albert-feedback/file.py:33-38` (the constants) and `:163` (the folder loop in `candidates`)
- Test: `tests/test_box_albert_feedback_file.py`

**Interfaces:**
- Consumes: `candidates(title: str) -> list[tuple[int, str, str]]` (unchanged) and `FRICTIONS_DIR = "docs/trackers/ledgers/frictions/"`.
- Produces: `OLD_FRICTIONS_DIR` no longer exists; `NOT_ENTRIES == {"readme.md"}`.

- [ ] **Step 1: Write the failing tests** in `tests/test_box_albert_feedback_file.py`:
  - Replace `test_a_friction_still_in_the_old_folder_is_a_candidate` with `test_an_evidence_file_in_the_old_folder_is_not_a_candidate`. It sets `world.friction_rows = [row("Evidence — edit tool drops the final newline", path="docs/trackers/frictions/edit-newline.md", rid="f")]`, runs `good()`, and asserts the output is the key line followed by `candidates: none` (the shape of the neighbouring tests).
  - Delete `test_the_old_ledger_and_its_statistics_are_not_candidates`. The ledger `frictions.md` is gone and the old folder is no longer searched, so the test above covers `statistics.md` too.
  - Add to `test_the_search_asks_for_open_bugs_and_the_frictions_without_a_semantic_filter` the assertion `assert not any("docs/trackers/frictions/" in json.dumps(f) for f in world.finds)`. The string `docs/trackers/ledgers/frictions/` does not contain it.
- [ ] **Step 2: Run them.** `python3 -m pytest tests/test_box_albert_feedback_file.py -q` → 2 failed (the new evidence test and the extended search test).
- [ ] **Step 3: Implement.** In `file.py` delete `OLD_FRICTIONS_DIR` and its comment, shorten the `NOT_ENTRIES` comment to say that a collection readme is no entry, set `NOT_ENTRIES = {"readme.md"}`, and make the `frictions` comprehension in `candidates` search `FRICTIONS_DIR` alone.
- [ ] **Step 4: Run the tests.** `python3 -m pytest tests/test_box_albert_feedback_file.py tests/test_box_verbs_write_only_through_the_door.py -q` → all passed.
- [ ] **Step 5: Live check, read-only.** In a scratchpad `codescout py` script, load `file.py` by path with `importlib.util.spec_from_file_location` (`codescout py` starts Python with `-P`) and print `candidates("Agents pass a sibling tool's parameter name")`. Expected: a line for `docs/boxes/quality/frictions/2026-11-10-agents-pass-a-sibling-tool-s-parameter-name.md` and no line that starts with `docs/trackers/frictions/`. Do not run the verb itself: it writes an entry.
- [ ] **Step 6: Commit** `.codescout/scripts/albert-feedback/file.py` and `tests/test_box_albert_feedback_file.py` by pathspec: `fix(albert-feedback): the friction search reads the migrated collection only`.

---

### Task 2: A `known` entry cites a friction by its entry key

**Files:**
- Modify (through `codescout call doc`): `docs/boxes/quality/albert-feedback/readme.md`. Three places on 2026-11-21: the `known` status line (line 53), the duplicate-search rule (line 59) and the `**Known?**` line of the entry template (line 80). Each names `docs/trackers/frictions/...` as the citation for a friction.
- Modify (through `codescout call doc`): `docs/boxes/quality/albert-feedback/2026-11-17-a-language-server-that-is-still-loading-reads-as-no.md`, the `**Known?**` paragraph.
- Modify (through `codescout call doc`): `docs/boxes/quality/albert-feedback/2026-11-17-semantic-search-limit-1000-leaks-a-knn-error-limit-0-returns.md`, the `**Known?**` paragraph.
- Create: `tests/test_box_albert_feedback_ledger.py`

**Interfaces:**
- Produces: the citation form `[[<entry key>]]`. The key is the file name of a frictions entry without `.md`, for example `[[2026-11-10-agents-pass-a-sibling-tool-s-parameter-name]]`.
- Why this form (measured 2026-11-21): `doc get id=[[2026-11-10-agents-pass-a-sibling-tool-s-parameter-name]]` returns the entry. `doc get id="frictions:FR-11"` is refused (it names an entry token of the readme, not a document). Entry `0670bd4f7347abe0` cites `[[quality-frictions:FR-2]]` in its body and `include_links` shows no outgoing link.

- [ ] **Step 1: Write the failing tests** in `tests/test_box_albert_feedback_ledger.py`. They read the files as text (no YAML library), as `tests/test_box_frictions_schema.py` of plan A does:
  - `test_the_ledger_rules_cite_a_friction_by_key`: the readme of the ledger holds no `docs/trackers/frictions/` and holds `[[`.
  - `test_no_known_entry_cites_the_old_friction_folder`: for every `*.md` in `docs/trackers/ledgers/albert-feedback/` whose frontmatter has `status: known`, the text holds no `docs/trackers/frictions/`.
  - `test_a_friction_key_cited_by_a_known_entry_exists`: every `[[2026-…]]` token in a `known` entry has a file `docs/trackers/ledgers/frictions/<key>.md`.
- [ ] **Step 2: Run them.** `python3 -m pytest tests/test_box_albert_feedback_ledger.py -q` → the first two fail; the third passes (no known entry cites a key yet).
- [ ] **Step 3: Edit the readme** with one `codescout call doc` update using `body_edits` (read `codescout call doc '{"action":"get","id":"…","full":true}'` first to copy the exact lines). In the three places, say that a friction is cited as `[[<entry key>]]` and that a bug is still cited by its `docs/issues/...` path.
- [ ] **Step 4: Edit the two `known` entries that cite the old folder.** The `**Known?**` paragraph of the language-server entry cites two evidence files. Replace `docs/trackers/frictions/symbols-zero-matches-hides-a-failed-language-server.md` with `[[2026-11-10-symbols-answers-0-matches-as-success-when-the-language]]` ([[2026-11-10-symbols-answers-0-matches-as-success-when-the-language:FR-5]]) and `docs/trackers/frictions/references-zero-warning-blames-a-warming-index.md` with `[[2026-11-10-references-blames-a-warming-index-when-the-name-only-matches]]` ([[2026-11-10-references-blames-a-warming-index-when-the-name-only-matches:FR-1]]). Before each replacement, read the target entry's `**Detail:**` line and check that it links the evidence file you replace; if it does not, find the right entry with `grep` for the evidence file name in `docs/trackers/ledgers/frictions/` (`extra` is not filterable through `find`), and report the mismatch. Keep the other two citations of the paragraph (the archived issue and the cluster) as they are. In the semantic-search-limit entry, replace `docs/trackers/frictions/semantic-search-is-almost-unused.md` (its "Related friction") with `[[2026-11-10-semantic-search-is-almost-unused]]`, after the same `**Detail:**` check. Entry bodies have no headings, so each edit is a `body_edits` item with `heading` set to `"^"` and `action` set to `"edit"`.
- [ ] **Step 5: Check the keys resolve.** `codescout call doc '{"action":"get","id":"[[2026-11-10-symbols-answers-0-matches-as-success-when-the-language]]"}'` and the same for the second key. Both must return `"kind": "entry"`.
- [ ] **Step 6: Run the tests.** `python3 -m pytest tests/test_box_albert_feedback_ledger.py tests/test_box_albert_feedback_file.py -q` → all passed. Then `git status --short docs/trackers/ledgers/albert-feedback` must list only the readme and the two entries of Step 4.
- [ ] **Step 7: Commit** the readme, the two entries and the test by pathspec: `docs(albert-feedback): a known entry cites a friction by its entry key`.

---

## Not in this plan

- `candidates()` reads no status, so a friction marked `duplicate` or `not-a-friction` is still listed. The design says "open bugs and frictions" but the code never filtered frictions by status. Changing that is a separate decision.
- The 16 evidence files and `statistics.md` stay in `docs/trackers/frictions/` (an operator decision, design § 2). Their links are step 5 of the design's order and are not part of this plan.
