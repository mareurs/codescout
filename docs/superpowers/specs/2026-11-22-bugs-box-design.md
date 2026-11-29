---
id: '6c547e9e22911ae2'
kind: spec
status: active
title: 'Bugs box: a built-in issues template, a box for new bugs, legacy docs/issues kept: design'
anchors:
- src/librarian/tools/doctor.rs#is_bug_record sha256:8e550f3b0b5a5336a90a4694e1b9d36a84db8914dc2c07fc30211638057cc018
- src/librarian/tools/doctor.rs#closing_advisory sha256:b68cb82bd17e1b4d2f2f09fc454248b29703294058108d38042af6fa3c8ab57b
- src/librarian/tools/doctor.rs#refuse_unanchored_archive sha256:8f2854e072afbb6195a6ebcefe3fdbe4d7c1dfe1e4f11e32d6807356c28439c5
- src/cli/boxes/templates/issues/readme.md sha256:c7fc05098f6acb0705541c2cbd803e5e0ab15d505554f608b932fe5ece857a92
- src/cli/boxes/templates.rs#builtin sha256:1cd729a5551327b4ad4463060208510792b58157c2bb071c5e12e4c5971479e9
---

# Bugs box: design

## Intent

New bugs go into a box. The box teaches its own use: its readme says what a bug is, how an entry ends and how to add one. A verb adds the entry, so no session copies or reads a 250-line template. The classification of bugs by cluster is not part of the box. The box comes from a built-in template, so every repository that uses codescout can make the same box.

Why: `docs/issues/_TEMPLATE.md` is 251 lines. 165 of them are one HTML comment of procedure, and an agent must read it all to copy the file. The `## Class fit` section and the `cluster/` tag add work to every bug. The operator wants less overhead per bug and a place that shows how to add one.

## Operator decisions (2026-11-22)

- `docs/issues/` becomes a box, with its own verbs and trackers (the operator's words: "utilitarele lui, trackerele lui").
- The classification pattern is dropped: it adds much overhead.
- Whoever creates an issue is shown the box and how to add. The template (or what replaces it) is read once per session, at most.
- The box is a built-in template, so that other people can use it.
- Placement: option D. New bugs go to a box under `docs/trackers/ledgers/`. The 628 live and 1187 archived files in `docs/issues/` stay where they are.
- Checks: option D2. The fix-anchor check is generalised now to cover box entries. The caveat and claim checks wait for a follow-up.

- Order: option 2 (2026-11-22). The template, the D2 check, the banner on `_TEMPLATE.md` and the duplicate-search scripts are built now. This repository's own box is made after box core part 2 merges, and it uses the core `add` verb. This repository gets no verb of its own.


## What exists (each item read or run on 2026-11-22)

- A box is a collection folder under `docs/trackers/<lifetime>/<key>/`. `place()` in `src/librarian/lifecycle/layout.rs` returns `None` for any other path, and a test asserts `place("docs/issues/2026-01-01-x.md").is_none()`. So `docs/issues/` itself cannot become a box without a change to `place()`.
- A template is one `.md` file: frontmatter plus a body. `codescout box new <template> <key> --title ...` turns it into the box's `readme.md` and copies nothing else (`src/cli/boxes/templates.rs`, `new.rs`). A verb is a script in `.codescout/scripts/<key>/<verb>.py` and is not part of a template. The built-in set is `worklog`, and the test `the_builtin_set_is_worklog_and_it_parses` asserts exactly that.
- A repository adds a template as `.codescout/templates/<name>.md`. A built-in template is `src/cli/boxes/templates/<name>.md` plus a line in `builtin()`.
- The open view `codescout box <key>` prints the readme body on every call (`open_box`, `readme_body` in `src/cli/boxes/open.rs`). Only the core card is shown once per session, and that logic belongs to the caller of `open_box`. So a long readme is printed again on every open.
- A readme takes the key of its folder (`src/librarian/identity/key.rs`). `docs/trackers/ecc-integration/issues.md` already has the key `issues`, so a box folder named `issues` would collide. This design uses the box key `bugs`. Whether `bugs` is free is not checked.
- A box entry has `kind: entry`, `entry_kind`, `status`, `status_since` and `created`. The 628 legacy files have `kind: bug` and `opened`. Whether the box reader accepts them as entries is not tested. Under D the legacy files stay outside the box, so this does not block the work.
- The bug checks key on `kind == "bug"`: `closing_advisory` (`src/librarian/tools/doctor.rs:7622`) and a guard near line 7672 refuse or warn when a bug closes as `fixed` or `mitigated` without a `## Fix provenance` section. A box entry does not meet them today. The caveat check (`unverified:`) and the dead-claim check (`taken`, `claimed_by`) were not read.
- Classification is enforced by `.codescout/requirements.toml` (the server, at `doc create` of `kind: bug`), by `scripts/pre-commit-ledger-counts.py` CHECK 3 (the commit hook) and by tests (`tests/issue_clusters.rs`, 81 matches). A box entry has `kind: entry`, so the server rule does not apply to it.
- Existing hand-made box verbs: `add.py` in `horizon` and `residuals` (two equal copies), `file.py` in `albert-feedback`. Each has its own test. The Horizon entry `one-shared-add-verb-for-every-box` records the cost of a third copy.

- Box core part 2 is half built on `feat/box-core-part-2-20261121`, in the worktree `.worktrees/box-core-part-2-20261121` (head `1b5115b9f` when read). Its commit `6225453dc` makes `add` a core verb. A script with a core verb's name never runs (`never_runs_a_script`, `src/cli/boxes/core.rs:64`). Reported by the builder check from the part 2 plan, and not read by me: Task 7 deletes the `add.py` copies of `horizon` and `residuals`, Task 4 adds a core `close`, and Task 9 makes a readme body of more than 2,000 bytes a `check` finding.
- Two tests read the comment block of `docs/issues/_TEMPLATE.md`: `src/librarian/tools/doctor.rs:24979` and `src/prompts/mod.rs:2969`. `CLOSING_SECTION` and a test in `src/librarian/tools/update.rs:4324` name the file. Replacing the comment block turns them red.
- A status of class `deferred` needs a `revisit_by` date (`needs_revisit`, `src/librarian/lifecycle/schema.rs:37`).
- A non-blank body replaces the entry template (`src/librarian/tools/create_lifecycle.rs:266-273`). Only a blank body gets the skeleton.
- Reported by the builder check, and not read by me: an undeclared key such as `no_fix_commit` gives `FieldUndeclared` (`src/librarian/lifecycle/entry.rs:334-336`). Doctor's sweep `terminal_status_without_fix_anchor` selects only `kind = 'bug'` (`src/librarian/tools/doctor.rs:7951`), and the catalog has no `entry_kind` column. Two scripts search `kind="bug"` for duplicates: `.codescout/scripts/frictions/note.py:303` and `.codescout/scripts/albert-feedback/file.py:167`.


## Goals

- `codescout box new issues <key> --title "<title>"` makes a bug box in any repository.
- This repository gets the box `bugs` at `docs/trackers/ledgers/bugs/`.
- `codescout box bugs add` creates a bug entry with the skeleton, without a copy of a template.
- The open view of the box is short enough to print on every call.
- Closing a box entry as `fixed` or `mitigated` meets the same fix-anchor rule as a `kind: bug` file.
- Every place that tells an agent to file a bug or to list open bugs points to the box.

## Non-goals

- Moving or converting the legacy files in `docs/issues/`.
- A once-per-session display of a box readme. It is a binary change and a separate idea.
- A shared `add` verb. Box core part 2 provides it. This work writes no verb.
- Doctor's sweep (`terminal_status_without_fix_anchor`, `fix_anchor_missing_patch_id`) over box entries, the caveat check and the claim check. They are follow-ups in `residuals`.
- Removing the classification code, the IC class files or the old tags. Legacy files keep them.

## Anti-goals

- A second classification, or a new required section that costs as much as `## Class fit`.
- A readme that an agent must read in full on every open.
- A new place where a bug can be filed, so that there are three: `docs/issues/`, the box and a third.

## Approaches

1. **Hand-made readme in `docs/issues/`.** Not possible: `place()` refuses the path, so the folder is not a box.
2. **Move everything into the box (B).** One corpus, one box. It moves 628 + 1187 files and re-points every citation (the grep for `docs/issues` finds hits in 60 files outside the folder). The cost is the largest and the benefit is cosmetic.
3. **Change `place()` so a collection can live anywhere (C).** It changes a core layout contract and its tests, and every tool that reads `docs/trackers/<lifetime>/`.
4. **New bugs to the box, legacy stays (D). Chosen.** Nothing moves. The corpus is split: `doc find kind=bug` sees the legacy files, and `codescout box bugs list` sees the new ones.

Within D, the operator chose D2: the fix-anchor check covers box entries now. The alternative D1 (checks later) left new bugs free to close without a fix anchor.

## The design

### 1. The template `issues`

A built-in template: `src/cli/boxes/templates/issues.md`, added to `builtin()`. It is not a singleton: the caller gives the key. `lifetime: ledger`. The entry kind is `bug`.

| Status | Class | Meaning |
|---|---|---|
| `open` | open | logged, not started or paused |
| `taken` | open | a live session holds it |
| `investigating` | open | worked, no live owner |
| `zombie` | open | not seen again, root cause not confirmed |
| `fixed` | terminal | root cause addressed, regression test, verified |
| `mitigated` | terminal | workaround only |
| `wontfix` | terminal | decision recorded in the entry |
| `superseded` | terminal | another entry covers it |

`zombie` is class `open` because a `deferred` entry needs a `revisit_by` date. `initial_status: open`. Fields: `severity` (enum `low`, `medium`, `high`, as in the legacy files), `claimed_by`, `unverified`, `no_fix_commit` and `last_observed` (scalars), and `related` (list). `commit: new-entries`. `key_style: dated`. `hot_cap` and `stale_after` follow `frictions`. The builder checks again that no field name is reserved (`is_reserved_field_name`).

The body of the template is the readme: a short card. The open view prints it on every call, and part 2 reportedly refuses a readme of more than 2,000 bytes, so the builder keeps it as short as the parts allow and measures it. The parts:

- when to open a bug, as a short list;
- the statuses above, one line each;
- how to add: `codescout box <key> add` (the core verb of part 2), with a blank body so the skeleton applies;
- how an entry ends: the fix-anchor grammar, in the literal tokens `## Fix provenance`, `- **SHA:**`, `- **patch-id:**` and `no_fix_commit`;
- the entry skeleton, in the `## Entry template` section that the lifecycle reader uses.

The skeleton has these headings: `Summary`, `Symptom`, `Reproduction`, `Root cause` (with a line for what measured it), `Evidence`, `Fix`, `Tests added`, `Resume`. There is no `Class fit`. The long explanations (the measurement history in the comment of `_TEMPLATE.md`) go to `docs/conventions/bug-file-reference.md`, which an agent reads only when a rule needs it. The readme links to it.

### 2. The box in this repository (phase 2, after part 2 merges)

`codescout box new issues bugs --title "Bugs"` makes `docs/boxes/quality/bugs/readme.md`. Entries are added with the core `add` and closed with the core `close`. There is no `.codescout/scripts/bugs/add.py` and no `tests/test_box_bugs_add.py`: a script named `add` never runs once part 2 lands.

### 3. The legacy folder

`docs/issues/` and its `archive/` stay. New files must not go there. `_TEMPLATE.md` keeps its frontmatter and its whole comment block, because two tests and five refusal texts read it. One line at the top of its body says that new bugs go to the box. A refusal for a new `kind: bug` file in `docs/issues/` is the builder's call (see below). The classification enforcement stays for the legacy files and is not removed in this work.

### 4. The fix-anchor check (D2)

Scope: the closing-time checks. `closing_advisory` and `refuse_unanchored_archive` accept a box entry with `entry_kind: bug` as well as a `kind: bug` file. They are called from `src/librarian/tools/update.rs:869` and `:879` and from `mv.rs:366`; the builder finds how an entry's kind reaches them. For a `kind: bug` file the advisory still points at `docs/issues/_TEMPLATE.md`. For a box entry it names the readme of the box, found from the entry's path (`place()` gives the collection key): `codescout box <key>`. A repository that makes the box from the built-in template has no `_TEMPLATE.md`, so it needs this second pointer.

The four grammar tokens are stated in `templates/issues.md`. A test reads that file for them, as the two existing tests read `_TEMPLATE.md`. Doctor's sweep stays on `kind = 'bug'`; extending it to box entries is a follow-up.

Tests: a box entry closed as `fixed` without a provenance section gets the same advisory, and the archive move gets the same refusal, as a `kind: bug` file. A box entry of another entry kind gets neither.

### 5. Text and scripts that point to the box

Phase 2 changes these, because they name a box that must exist first:

- `CLAUDE.md`, section Bug Tracking. It names the box and no longer names the template. `claude_md_stays_within_its_byte_budget` caps the file.
- Navigation Strategy line 5 and `.codescout/system-prompt.md`. Both use `kind=bug` today. They name `codescout box bugs list` for new bugs and keep `doc find kind=bug` for the legacy ones.
- `docs/TAXONOMY.md` and the prompt surfaces named in `src/prompts/README.md`. The rules for `ONBOARDING_VERSION` apply.
- The guide `project-activation-bootstrap`, and every guide served to all repositories, stay repo-neutral: they do not name the key `bugs`, because the caller chooses the key. A test enforces it. The builder chooses the wording.

Phase 1 changes the two scripts that search `kind="bug"` for duplicates (`frictions/note.py`, `albert-feedback/file.py`). They search the box entries too.

### 6. Follow-ups, filed in `residuals`

- The caveat check, the dead-claim check and doctor's fix-anchor sweep for box entries.
- A readme text that prints once per session.
- The companion plugin: `skills/tracker-hygiene/SKILL.md:241` says "promote to a bug file (`docs/issues/`)". It lives in another repository.
- Moving the legacy files, if the split corpus costs more than expected.

### 7. Order

- **Phase 1, now, on `experiments`:** the template and its tests; the D2 check and its tests; the banner on `_TEMPLATE.md`; the two duplicate-search scripts.
- **Phase 2, after part 2 merges:** `box new issues bugs`; the text and script changes of part 5 that name the box; the follow-up entries in `residuals`. Run `./scripts/gate.sh` once at each integration.

## Testing requirements

- Template: it parses; its statuses are four of class open and four terminal; its entry template is read by the lifecycle reader; a test finds the four grammar tokens in it; the built-in set is `issues` and `worklog`. Update `the_builtin_set_is_worklog_and_it_parses`.
- `box new issues bugs` in a scratch repository makes a readable box: `codescout box bugs`, `list`, `show` and `check` run without a refusal, and a `zombie` entry needs no `revisit_by`. This runs in phase 2, or earlier on the part 2 branch.
- D2: the cases in part 4, with a mutation run (`./scripts/mutation-probe.sh`) over the changed condition. The two old tests that read `_TEMPLATE.md` stay green.
- Duplicate-search scripts: a box entry and a legacy bug are both found.
- Text: the existing tests for the byte budget and for guide neutrality stay green.

## Left to the builder

- The exact field list beyond the names above, and the `hot_cap` and `stale_after` values.
- The wording of the readme, within the parts listed and the size limit.
- Whether `bugs` is a free key; the key gate decides (`codescout key-gate`).
- How an entry's kind reaches `closing_advisory` and `refuse_unanchored_archive`.
- Whether a hook refuses a new `kind: bug` file in `docs/issues/`.
- Whether the box reader accepts a legacy `kind: bug` file as an entry. It is not needed for D.

## To verify when the plan is written

- The part 2 claims that this design takes from the builder check: the 2,000-byte readme limit, the core `close`, and the deletion of the `add.py` copies. Read the part 2 plan and its branch.
- Whether part 2 has merged when phase 2 starts, and what its `add` does with a blank body (the skeleton) and with `--text`.
- How the lifecycle archives a box entry. A move into `<box>/archive/` makes the move guard apply once the kind check accepts it. Whether the core `close` does the same is not known.

## The calls I made (the operator can reject any of them)

- The template name is `issues` and the key in this repository is `bugs`. Reason: the key `issues` is taken.
- `zombie` is class `open`. Reason: a `deferred` status needs `revisit_by`, and the old rule kept a zombie open.
- `no_fix_commit` and `last_observed` are fields. Reason: the fix-anchor remedy and the zombie rule name them, and an undeclared key fails `check`.
- The skeleton drops `Environment`, `Hypotheses tried`, `Workarounds` and `References` as headings, and drops `Class fit`. Reason: the operator wants less overhead. A writer may still add any section.
- `_TEMPLATE.md` keeps its comment block and gets a banner. Reason: two tests and five refusal texts read it.
- D2 covers the closing-time checks only. Doctor's sweep is a follow-up. Reason: the catalog has no `entry_kind` column, so the sweep needs file reads or a path filter.
- This repository writes no verb. Reason: part 2 makes `add` a core verb, and a script of that name never runs.
- The long reference moves to `docs/conventions/bug-file-reference.md`. Reason: the open view prints the readme on every call.
- A writer gets the skeleton by adding with a blank body, then editing.
- Guides served to every repository do not name `bugs`. Only this repository's `CLAUDE.md` and `system-prompt.md` do.
- The classification code and tags stay for the legacy files. Reason: removing them rewrites history that other documents cite, and the box does not need it.

## Builder check (2026-11-22): answers and calls

The builder read the spec cold and checked it against the code. Four of its claims were verified by the lead and changed this document: part 2 is half built and makes `add` a core verb; two tests read the `_TEMPLATE.md` comment block; a `deferred` status needs `revisit_by`; a non-blank body replaces the skeleton. Its seven questions:

1. Build on part 2 or before it: the operator chose the split (phase 1 now, phase 2 after part 2).
2. Where the fix-anchor grammar lives: in `templates/issues.md` for box entries and in `_TEMPLATE.md` for legacy files. The advisory names the box readme for a box entry (my call).
3. Whether D2 covers doctor's sweep: no, closing-time checks only (my call).
4. Duplicate detection over both corpora: yes for the two scripts; the companion plugin is a follow-up (my call).
5. How a writer gets the skeleton: add with a blank body, then edit (my call).
6. How guides served everywhere name the box: they do not name the key (my call).
7. Whether `zombie` carries `revisit_by`: no; it is class `open` (my call).
