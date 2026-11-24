# Box Entry Tags Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A friction can carry tags (`system` and its fine tags), `note` files them, `check` finds tags that drifted, and the box core filters `list` and `find` on one tag.

**Architecture:** Phase 1 changes only the frictions box: `note.py` passes the built-in `tags` to `doc.create`, a vocabulary in the entry-template tracker says which tags are known, and `check.py` reports drift. Phase 2 changes the box core: `list` and `find` take `--tag`, the same finding moves into core `check`, and one repository-neutral sentence reaches every agent through the server instructions.

**Tech Stack:** Python 3 and pytest (`.codescout/scripts/frictions/`, `tests/test_box_frictions_*.py`); Rust for phase 2 (`src/cli/boxes/read.rs`, `src/prompts/source.md`).

**Spec:** `docs/superpowers/specs/2026-11-22-box-entry-tags-design.md` (approved 2026-11-22). Box core part 2 is merged into `experiments`, so this plan builds on it.

## Global Constraints

- The field is the built-in `tags` of `doc.create`. `tags` is a reserved frontmatter key: no readme may declare it as a field.
- A tag never blocks filing, except a tag with a bad shape in `note`: lowercase `[a-z0-9]+(-[a-z0-9]+)*`, at most 32 characters. Core imposes no shape (existing tags such as `cluster/alpha` have another one).
- The frictions readme body is 1990 of 2000 bytes. `codescout box frictions check` reports a readme body above 2000. Any readme edit must leave that check silent.
- The core sentence is repository-neutral: it must not name the frictions box (`src/prompts/README.md`, rule 10). `CLAUDE.md` is not edited.
- A script of the box prints `NOT DONE — <reason>` and exits 2 on a refusal; a `check` finding exits 1.
- Phase 1 touches no Rust. Commit each task by pathspec (`git commit -m ... -- <paths>`); the checkout is shared.

## Review Focus

- A tag given twice (`--tag a --tag a`, or in the flag and in the JSON): filed once, order kept.
- A tag with upper case, a space or an underscore: refused with the shape in the reason, and nothing filed.
- The vocabulary file is missing or has no `## Known tags` section: `note` still files and says the vocabulary was not found; `check` skips the once-used finding.
- An entry with no tags, which is every existing entry: no output line, no finding, `doc.create` gets no `tags` key.
- `list --tag x` where no entry carries `x`: the answer names the tag and the tags in use, not a bare empty list (phase 2).

---

## Phase 1: the frictions box

### Task 1: `note` files tags

**Files:**
- Modify: `.codescout/scripts/frictions/note.py` (`parse`, `read_fields`, `file_note`; new `TAG_SHAPE`, `MAX_TAG_LEN`)
- Test: `tests/test_box_frictions_note.py`

**Interfaces:**
- Produces: `read_fields(args)` returns a dict that also has `"tags": list[str]` (empty when none, deduplicated, order kept). `file_note` passes `tags=<that list>` to `codescout.doc.create` only when it is not empty.

- [ ] **Step 1: Write the failing tests** in `tests/test_box_frictions_note.py`, using the file's own `world` fixture and its helper for running the verb (read how the existing tests call `main` first):
  - `test_a_tag_flag_reaches_doc_create`: `--tag system --tag harness-script` gives `world.creates[-1]["tags"] == ["system", "harness-script"]`.
  - `test_tags_in_the_json_input_reach_doc_create`: stdin `{"title": ..., "tool": ..., "tags": ["system"]}` gives `["system"]`.
  - `test_a_repeated_tag_is_filed_once`: `--tag a --tag a` and the JSON key together give `["a"]`.
  - `test_no_tag_passes_no_tags_key`: a call without tags has `"tags" not in world.creates[-1]`.
  - `test_a_tag_with_a_bad_shape_is_refused` (parametrize `"Env"`, `"python env"`, `"python_env"`, `"-x"`, `"a" * 33`): exit 2, stdout starts with `NOT DONE — `, mentions `tag`, and `world.creates == []`.
  - `test_tags_must_be_a_list_of_strings`: JSON `"tags": "system"` is refused the same way.

- [ ] **Step 2: Run** `scripts/with-slot.sh python3 -m pytest tests/test_box_frictions_note.py -q` and confirm the six new tests fail for the missing feature (not for a typo).

- [ ] **Step 3: Implement.** `parse` gets `p.add_argument("--tag", action="append", default=[])`. `read_fields` merges the flag values and `data.get("tags", [])` (flag values first), checks the type, checks each tag against `TAG_SHAPE` and `MAX_TAG_LEN`, and removes repeats with `dict.fromkeys`. Refusals are `Refusal(...)` and name the shape. Update the module docstring (flags, JSON key, refusal list). `file_note` adds `tags=...` to the `doc.create` call when the list is not empty.

- [ ] **Step 4: Run** the whole file and `tests/test_box_frictions_*.py`; all pass.

- [ ] **Step 5: Commit** `feat(frictions): note takes --tag and a JSON tags list and files them through doc.create's built-in tags`.

### Task 2: the vocabulary and the line `note` prints

**Files:**
- Modify: `docs/trackers/frictions/entry-template.md` (new section `## Known tags`; this file has no entry prefix and no `id:`, so edit it directly with heading and action)
- Modify: `docs/trackers/ledgers/frictions/readme.md` (the `note` line in "Verbs")
- Modify: `.codescout/scripts/frictions/note.py` (new `TEMPLATE_REL`, `known_tags`, `tag_lines`; `file_note` prints them)
- Test: `tests/test_box_frictions_note.py`

**Interfaces:**
- Consumes: Task 1's `fields["tags"]`.
- Produces: `TEMPLATE_REL = "docs/trackers/frictions/entry-template.md"`; `known_tags(root: str) -> dict[str, str] | None`, mapping each tag to its meaning, `None` when the file or the section is missing; `tag_lines(tags: list[str], known: dict[str, str] | None) -> list[str]`. Task 3 uses `known_tags` through `admit.note`.

**Decision (my call, not the operator's):** the spec put `## Known tags` in the readme. The readme body has 10 bytes of room, so the vocabulary goes in the entry-template tracker, whose section is named "Vocabularies" and which the readme already links.

- [ ] **Step 1: Write the failing tests.** Use `tmp_path` as `CODESCOUT_PROJECT` for these, with the template written under `TEMPLATE_REL`:
  - `test_known_tags_reads_the_bullets_of_the_section`: a template with `## Known tags` and the lines ``- `system` — anything outside a codescout tool`` and ``- `os-package` — a missing OS package`` gives `{"system": "anything outside a codescout tool", "os-package": "a missing OS package"}`; a bullet after the next `## ` heading is not read.
  - `test_known_tags_is_none_without_the_file_or_the_section`.
  - `test_note_prints_the_tags_as_known`: with `--tag system` and `system` known, stdout has the line `tags: system (known)`.
  - `test_note_names_a_new_tag_and_still_files`: `--tag brand-new` prints `new tag: brand-new (add it to Known tags in docs/trackers/frictions/entry-template.md if it should stay)`, and the entry is created, exit 0.
  - `test_note_says_when_the_vocabulary_is_missing`: line `tags: system (vocabulary not found)`.
  - `test_note_without_tags_prints_no_tag_line`.
  - The existing tests that compare whole stdout stay unchanged and must still pass.

- [ ] **Step 2: Run** them; the new ones fail.

- [ ] **Step 3: Implement** `known_tags` (read `Path(root) / TEMPLATE_REL`; take the lines between `## Known tags` and the next `## ` heading; a bullet matches ``^- `([^`]+)`\s*[—-]\s*(.+)$``), `tag_lines` (one line `tags: a, b (known)` for the known tags, one `new tag: x (...)` per unknown tag, one `tags: ... (vocabulary not found)` line when `known is None`), and print them after the `evidence:` line and before `candidates:`. Add the section to the template with the starting set `system` (anything outside a codescout tool), `harness-script` (a script of this repository's harness, e.g. `bundled/fmt-mine.sh`), `os-package` (a missing or wrong OS package), `python-env` (the Python environment). Add one sentence on how to add a tag (add a bullet) and that `tool` names the script or binary for a system friction. In the readme, add `--tag <t>` (repeatable; `system` marks a friction outside a codescout tool; known tags: the template) to the `note` line and shorten other words there so the body stays at or below 2000 bytes.

- [ ] **Step 4: Verify.** Run the note tests, then `codescout box frictions check` and confirm it prints no readme-budget finding (its only output may be findings of entries, as before).

- [ ] **Step 5: Commit** `feat(frictions): the Known tags vocabulary lives in the entry template, and note says which tags are known and which are new`.

### Task 3: `check` reports drifted and once-used tags

**Files:**
- Modify: `.codescout/scripts/frictions/check.py` (`findings`, new `tag_findings`; update the docstring's findings list)
- Test: `tests/test_box_frictions_check.py` (extend `FakeCodescout.add` with a `tags=()` keyword that sets `"tags"` on the stored doc)

**Interfaces:**
- Consumes: `admit.note.known_tags(root)` (Task 2); each doc from `codescout.doc.get(full=True)` has a top-level `"tags": list[str]` (verified against the real catalog).
- Produces: `tag_findings(docs: list[dict], known: dict[str, str] | None) -> list[str]`.

- [ ] **Step 1: Write the failing tests:**
  - `test_tags_that_differ_only_in_spelling_are_a_finding`: one entry tagged `python-env`, one tagged `python_env`; a line names both spellings.
  - Same for case, `/` and a trailing `s` (parametrize `("os-package", "os-packages")`, `("a/b", "ab")`).
  - `test_a_tag_used_once_and_not_known_is_a_finding`: the line names the tag and the entry key.
  - `test_a_tag_used_once_and_known_is_clean`.
  - `test_a_tag_used_twice_is_clean_even_when_unknown`.
  - `test_a_missing_vocabulary_skips_the_once_used_finding` (`known is None`; the drift finding still runs).
  - `test_entries_without_tags_add_no_finding`.
  - The drift rule: two spellings with the same key `re.sub(r"[-_/]", "", tag.lower())` after one trailing `s` is removed. It does not catch synonyms (`env` and `environment`); the vocabulary is the answer to those.

- [ ] **Step 2: Run** `scripts/with-slot.sh python3 -m pytest tests/test_box_frictions_check.py -q`; the new tests fail.

- [ ] **Step 3: Implement** `tag_findings` and call it from `main` beside `findings(docs)`; read the vocabulary with `admit.note.known_tags(root)`. Findings exit 1, like the others.

- [ ] **Step 4: Run** all `tests/test_box_frictions_*.py`; all pass.

- [ ] **Step 5: Commit** `feat(frictions): check reports tags that differ only in spelling and a tag used once outside Known tags`.

### Task 4: live round trip (no new code)

- [ ] **Step 1:** Tag the existing friction `2026-11-22-system-fmt-mine-sh-refuses-to-format-a-file-whose-every-hunk…` by hand: `codescout call doc '{"action":"update","id":"<its id>","patch":{"tags":["system","harness-script"]}}'`. Find its id with `doc find` on its `rel_path`.
- [ ] **Step 2:** `codescout call doc '{"action":"find","filter":{"tags":{"contains":"system"}}}'` returns that entry and no other.
- [ ] **Step 3:** `codescout box frictions check` has no tag finding (both tags are known).
- [ ] **Step 4:** Say in the report that `note --tag` against the real binary was not run, or run it once with `--no-evidence` on a title that is a real friction. Do not file a probe entry.
- [ ] **Step 5:** Commit the tag change if the box does not auto-commit it.

---

## Phase 2: the box core

Phase 2 edits `src/cli/boxes/`, which other sessions use. The seams below were read on 2026-11-22; read them again before editing.

### Task 5: core `list` and `find` take `--tag`

**Files:**
- Modify: `src/cli/boxes/read.rs` (`ListArgs`, `list_args`, `list`, `FindArgs`, `find_args`, `find`; the usage text comes from the `CORE` table in `src/cli/boxes/core.rs`)
- Test: the `#[cfg(test)]` module of `read.rs`; `tests/cli_box.rs` for one run of the real binary

**Interfaces:**
- Consumes: `EntryMeta.tags: Vec<String>` (`src/librarian/lifecycle/entry.rs:60`) through `Row.node.meta`.
- Produces: `list --tag <t>` and `--tag=<t>`; the same on plain `find`. One tag per call. `--json` entries get a `tags` array.

- [ ] **Step 1: Notice first.** `post_notice` to the other sessions: title "box core: list and find get --tag; card line and server instructions grow by a few bytes", body naming `read.rs`, `core.rs` and `source.md`. Then `git log` those files on `feat/box-timeline-20261122`, `feat/default-box-20261122` and `feat/box-batched-commits-20261122` and rebase onto what has merged.
- [ ] **Step 2: Write the failing tests:** `list --tag x` keeps only entries whose tags hold `x`; the hidden-entry footer counts only entries of that tag; `--tag` without a word is refused with the usage line; `list --tag nope` (no entry has it) prints a line naming `nope`, the scope searched (live entries; `--all` adds closed ones) and the tags in use; `find <text> --tag x` filters the same way; `--json` carries `tags`.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test -p codescout cli::boxes::read -- --nocapture` for the new test names; they fail.
- [ ] **Step 4: Implement.** The tag test joins the `of_status` predicate in `list`, so a row of another tag is counted in neither hidden number. The usage line of `list` and `find` in `CORE` gains `[--tag <t>]`; the card must stay within its 800 bytes (its test names the remedy). Keep `--meaning` refusals intact.
- [ ] **Step 5: Run** the box tests (`cargo test -p codescout cli::boxes` and `--test cli_box`), then the gate once at the end of the phase.
- [ ] **Step 6: Commit** `feat(box): list and find take --tag and filter on the entries' tags`.

### Task 6: core `check` takes the tag drift finding

**Files:**
- Modify: `src/cli/boxes/check.rs`; `.codescout/scripts/frictions/check.py` and its tests (the tag findings move out)
- Test: the module tests of `check.rs`

- [ ] **Step 1:** Scout `check.rs` (the `Repo::check` shape) and decide whether a vocabulary can be read generically. If core cannot read the template file, keep only the spelling-drift finding in core and leave the once-used finding in the frictions `check.py`. Say which in the commit message.
- [ ] **Step 2: Write the failing tests** for the spelling-drift finding on a scratch box (same rule as Task 3), with entries that have no tags adding no finding.
- [ ] **Step 3:** Implement, then remove from `check.py` and its tests exactly what moved.
- [ ] **Step 4:** Run the box tests and `tests/test_box_frictions_check.py`.
- [ ] **Step 5: Commit** `feat(box): check reports tags that differ only in spelling; the frictions check keeps the vocabulary finding`.

### Task 7: one sentence in the server instructions

**Files:**
- Modify: `src/prompts/source.md` (the `server_instructions` surface; the slice cap is 2048 bytes, `src/prompts/mod.rs:20`)
- Test: the slice tests of `src/prompts/` that name the cap

- [ ] **Step 1:** Read `src/prompts/README.md` § Verify the slice and § Rules. Measure the slice before the edit.
- [ ] **Step 2:** Add a sentence of about 200 bytes that does not name the frictions box: "Box entries can carry tags: `list` and `find` take `--tag`, and a tag is created by using it. `codescout box help` says more." Place it with the box lines. Make room by shortening neighbours, not by raising the cap.
- [ ] **Step 3:** Run the prompt tests (`cargo test -p codescout prompts`); the slice test, the repository-neutrality test and the surface budget test pass. `ONBOARDING_VERSION` does not change for this surface.
- [ ] **Step 4:** Check that `codescout box help` names `--tag` in the `list` and `find` lines (it is built from `CORE`).
- [ ] **Step 5: Commit** `docs(prompts): the server instructions say that box entries carry tags that list and find filter on`. Ship this with Task 5 or after it, never before: it promises the flag.

## Self-review notes

- Spec coverage: steps 1 to 5 of the spec are Tasks 1 to 3 (the vocabulary place changed, marked above); steps 6 to 8 are Tasks 5 to 7. The hand tag of the `fmt-mine` entry (spec non-goals) is Task 4.
- The spec's example of drift (`env` and `environment`) is not caught by the rule it also states; Task 3 keeps the rule and says so.
- A tag used once and outside Known tags makes `check` exit 1 until a bullet is added or a second entry uses it. That is the spec's intent (a nudge to curate the vocabulary), and the one thing the operator may want to soften.
