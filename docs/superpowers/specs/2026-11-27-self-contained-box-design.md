---
anchors:
- src/cli/boxes/names.rs#box_scripts_dir sha256:3622c1f13c17b633bbaa51435ab218c9c5c0bb5a0bfd0b0feb363a33c43660ba
- src/cli/boxes/names.rs#scripts_rel sha256:495bc39f5a220667786df067f1b2c539bb6e6d88bc922c477d0ff00aed106afd
- src/cli/boxes/on_box.rs#verb_home sha256:028ee5e12b378909b4b11d01280ae6d6f7d540312420d4d6a93992e1b4d339ff
- src/librarian/lifecycle/file_contract.rs#evaluate sha256:69c6da91d0eda93093a79c5a8a960408e7b47e0ec77c419035ef8bb30fb4d1f5
- src/librarian/lifecycle/file_contract.rs#gate_status sha256:411ae8a5c58e5c3a8af33b76ed6942cd7c4eae45a5c3b40889d6fed763060bfa
- src/librarian/lifecycle/schema.rs#KEY_FILES sha256:bb9b93be939699ed73aa6b63c4bd2ab3f96c62e807c694699d7a9c6ab517bca3
---

# A box holds its own code: the self-contained box

Date: 2026-11-27. Status: approved by the operator on 2026-11-27. Size: a project.
Source: a brainstorm with the operator on 2026-11-27, and the eval-harness box of the peer session
`albert:4ea59c99` in `extended-crawler` (`docs/boxes/extraction-eval/`, branch `marius-refactor`).
Rests on: `docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md` (one model: the
files of an entry), and the IRON LAW of `CLAUDE.md` (one model and one method per job).

## Intent and why

The project says "a box is a folder that teaches its own use" (`CLAUDE.md`, "Boxes"). The data of a
box lives in `docs/boxes/<box>/`, but its code lives in `.codescout/box/scripts/<box>/<collection>/`.
So the folder does not hold everything that it needs, and a box cannot be copied, read or reviewed
as one unit.

The eval harness in `extended-crawler` shows the need. Its box `extraction-eval` has seven
collections. A case is input pages plus the expected people. A runner and a scorer must read every
case and write a `statistics` entry. Today:

- The first case keeps `expected.json` and `html_texts.json` in `.hidden/<key>/`, because they hold
  real people's names, and its body gives their sha256 by hand (extended-crawler commit `8df9851`).
  No rule says which files a case must have, and nothing checks the hashes.
- "A case is `labelled` only when its input is attached" is prose in the readme. No command
  refuses a `labelled` case without input.
- The probe script `sync_runs.py` sits in `probes/files/<key>/`. It is no verb, so it needs no test,
  and it has none.
- A runner that spans `live-cases` and `statistics` has no home. A verb lives in one collection's
  folder (`scripts_rel`, `src/cli/boxes/names.rs`) or at the root. `codescout box <box> <verb>`
  already routes to the one collection that has the verb (`verb_home`,
  `src/cli/boxes/on_box.rs`), but the verb still runs as that collection's verb, and the helper
  writes only to that collection (`CODESCOUT_BOX_KEY`, `src/cli/py/codescout.py`).

This repository has the same shape twice more: `quality/probes` and `codescout/tool-usage-patterns`
attach their scripts to entries (52 attached files in 6 collections on 2026-11-27, 45 of them
scripts).

## Goals

1. A box folder holds its readme, its collections, the entries and their files, and its code with
   the tests of that code. Copy the folder and you have the whole box, except its regenerable state.
2. A verb can belong to a box, not only to one collection. `codescout box extraction-eval score`
   runs a verb that reads `live-cases` and writes `statistics`.
3. A collection readme can declare, per entry kind, which files an entry must own and which JSON
   Schema a JSON file must satisfy. The core `check` enforces it.
4. A file that must stay out of git (personal data) can still be checked: the entry commits its
   sha256, and `check` verifies the hash where the file is present.
5. There is one place for verbs. `.codescout/box/scripts/` goes away in every repository that
   adopts the new binary.

## Non-goals

- **Boxes inside boxes (any depth).** The address stays `<box>/<collection>` (`Address`,
  `src/librarian/lifecycle/address.rs`). See Approaches, decision 2.
- **An entry that is a folder.** An entry stays `<key>.md` with `files/<key>/` and `.hidden/<key>/`.
  See Approaches, decision 3.
- **New field types** (number, date, `ref`) and **checks across collections**. They are separate
  work (see "Related work").
- **Templates of a whole box** (several collections in one template). A template stays one
  collection. No second case needs a box template yet.
- **A store for hidden files.** How the hidden files travel between machines (rsync, a share) is the
  operator's choice. Codescout only verifies them.
- **A runner or scorer for `extraction-eval`.** That is the peer's work, built on this design.
- **The scripts already attached to entries** (45 in `files/<key>/` of this repository on
  2026-11-27, and `sync_runs.py` of the peer). They are already in the box folder, so Goal 1 holds
  for them. They stay entry files under the 2026-11-24 decision, with no test rule. A box owner may
  later turn a script that runs again and again into a verb with a test (the operator, 2026-11-27).

## Anti-goals

The design fails, even if it works, when:

- The old verb place still works after the move. Then the repository has two places for verbs.
- `check` reports a contract as met while a hidden input file has changed. The hash must catch it.
- `check` fails on a clone that lacks the hidden files only because they are absent. Absence is
  stated as the limit of the check, not reported as a defect
  (`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`).
- A box verb writes an entry without the door. The door rule holds for box verbs as for collection
  verbs (`tests/test_box_verbs_write_only_through_the_door.py`).

## Constraints

- The IRON LAW of `CLAUDE.md`: one way per job, known patterns, few turns, token economy.
- The 2026-11-24 attachments design stays in force: a file in `files/<key>/` or `.hidden/<key>/` is
  never a verb, and the verb rules do not apply to it.
- Verbs run with the user's full rights (`.codescout/harness.md`, "Safety"). Moving them into
  `docs/` changes where code sits, not who can run it.
- The state of verbs stays regenerable and uncommitted.
- `codescout box` is supported on Unix only (`.codescout/harness.md`, "Platforms").
- At least three repositories have verbs in the old place: this one (10 collection verbs, 2 root
  verbs: `measure`, `repoint`), `../claude-plugins` (`frictions/frictions/`, `patterns/`) and
  `../claude-plugins-regroup-experiment`. `../claude-plugins/.codescout/box/scripts/patterns/patterns/hold-ack-probe/`
  holds an experiment (markdown, prompts, results, a plugin) and no verb.
- The artifact identity work (E7) is changing the identity layer now. This design must not change
  how keys are derived.

## Approaches

The operator decided four things on 2026-11-27.

### Decision 1: where the code of a box lives

- **A. In the box folder. Chosen.** `docs/boxes/<box>/scripts/` and
  `docs/boxes/<box>/<collection>/scripts/`. The box becomes one unit. It follows the reason the
  2026-11-24 design gave against approach B there: helpers that "sit apart from the entries that
  explain them".
- **B. Keep the split, and only make entries and fields richer.** Lost: the runner that spans
  collections still has no home, and the box is still not one unit.

### Decision 2: how deep boxes nest

- **A. Two levels, as today. Chosen.** A box holds collections and its own code.
- **B. Any depth.** Gains (grouping above a box, shared code per level, scoped views) have no
  current case. Costs: `parse_target` accepts one `/` only; the readme key `<box>-<collection>`
  already collides (box `a-b` + `c` against `a` + `b-c`, see
  `a_joined_readme_key_collision_is_a_duplicate` in `src/librarian/identity/gate.rs`) and depth adds
  more ways to collide; every folder must declare whether it is a box or a collection; about 40
  files assume two levels. Revisit when a second eval box exists and a flat box becomes hard to read.

### Decision 3: the shape of an entry with data

- **E1. Keep `<key>.md` + `files/<key>/`, and add a file contract per kind. Chosen.** One new readme
  key; no migration; the 2026-11-24 decision stays.
- **E2. The entry becomes a folder (`<key>/entry.md` + data).** Lost: two shapes of entry or a
  migration of every entry; it changes `place()` and the key derivation; it gives nothing E1 cannot.
- **E3. The data goes into frontmatter.** Lost: needs nested field types and large frontmatter, and
  the input pages still cannot go there.

### Decision 4: personal data in entry files

- **P3. The files stay local, and the entry commits their sha256. Chosen.** A clone can verify that
  it scores the same input.
- **P1. `.hidden/` only.** Lost: nothing proves that two machines hold the same input.
- **P2. Commit redacted pages.** Lost: the score then measures redacted text, not the real input.

## Design

### Layout

```
docs/boxes/
  scripts/                        root verbs (today .codescout/box/scripts/<verb>.py)
    measure.py
    tests/test_measure.py
  <box>/
    readme.md                     kind: box
    scripts/                      box verbs
      <verb>.py
      tests/test_<verb>.py
    <collection>/
      readme.md                   kind: collection
      scripts/                    collection verbs (today .codescout/box/scripts/<box>/<collection>/)
        <verb>.py
        check.py
        tests/test_<verb>.py
      <entry-key>.md
      files/<entry-key>/          committed with the entry (unchanged)
        hidden.sha256             the hashes of the hidden files of the entry
      .hidden/<entry-key>/        never committed (unchanged)
.codescout/box/state/             unchanged: regenerable, not committed
.codescout/box/templates/<name>/  a template is a collection folder: readme.md + scripts/
```

### Verbs

- `codescout box <box>/<collection> <verb>` runs `docs/boxes/<box>/<collection>/scripts/<verb>.py`,
  as today's collection verbs run.
- `codescout box <box> <verb>` resolves in this order: the box verb
  `docs/boxes/<box>/scripts/<verb>.py`; else the one collection that has the verb, as `verb_home`
  does today; else the refusal of today. So `codescout box quality note` keeps working. The same
  order holds for a box with one collection, which `aim()` (`src/cli/boxes/names.rs`) sends to its
  collection today: `aim()` must check the box verbs first. `check` reports a verb name that a box
  and one of its collections both have, because the box verb hides the other at the box key.
- A box verb runs with `CODESCOUT_BOX_KEY=<box>`. The helper gives it `codescout.box.box()` and
  `codescout.box.collection() is None`. Its writing calls (`add`, `now`, `edit`, `close`) take a
  `collection` argument that names a collection of the same box; a collection verb may omit it, as
  today. A box verb that omits it is refused with the list of its collections. Reads take the same
  argument.
- The commit step lands the entries a box verb created per target collection, each by that
  collection's commit mode. Today `Landing` (`src/cli/boxes/run_verb.rs`) and the path check of
  `commit.rs` accept one collection folder; for a box verb they accept the collection folders of
  that box.
- `scripts/` holds verbs (`<verb>.py` directly in it), their tests (`scripts/tests/`), and any file
  the verbs read: modules, schemas, prompts, data. Only a `.py` file directly in `scripts/` is a
  verb. `place()` skips `scripts/` as it skips `files/` and `.hidden/`, so a markdown file there is
  no document and gets no key.
- Root verbs live in `docs/boxes/scripts/` and run as today (`codescout box <verb>`,
  `codescout box runtime/runtime measure`).
- Every rule of "Add a verb" in `.codescout/harness.md` holds: no core name, one test per verb, the
  door only, the address from `codescout.box.key()`.
- The open view lists box verbs on the box view and collection verbs on the collection view, each by
  the first line of its docstring.

### Reserved names

- `scripts` becomes a reserved key for boxes and collections, because a box folder holds both its
  collections and its `scripts/` folder.
- `tests` is reserved today only because root verb tests sit at `.codescout/box/scripts/tests`
  (`RESERVED_KEYS`, `src/cli/boxes/new.rs`). After the move they sit in `docs/boxes/scripts/tests`,
  so `tests` is no longer reserved. This removes the friction the peer met (it had to rename its
  `tests` collection to `live-cases`).

### The file contract

A collection readme may declare `files`, keyed by entry kind:

```yaml
files:
  case:
    statuses: [labelled]               # the contract holds in these statuses; absent = every status
    required: [html_texts.json, expected.json]  # file names in the entry's files
    hidden: [html_texts.json, expected.json]    # these live in .hidden/<key>/ and are hashed
    schema:
      expected.json: scripts/expected.schema.json   # JSON Schema (draft 2020-12), path under the collection
```

- The core `check` of the collection checks every entry whose kind has a contract and whose status
  is in `statuses`: each `required` path exists (in `files/<key>/`, or in `.hidden/<key>/` for a
  `hidden` path), each `schema` file validates, and each hidden file matches its line in
  `files/<key>/hidden.sha256`.
- A hidden file that is absent on this clone is not a finding. `check` states the scope instead,
  for example `3 hidden files of 2 entries are not on this clone; their hashes were not verified`.
- A hidden file with no line in `hidden.sha256`, or a line with no file in the contract, is a
  finding.
- `hidden.sha256` uses the format of `sha256sum` (`<hex>  <path>`), so `sha256sum -c` can check it
  by hand. `add --attach F --hidden` and `edit --attach F --hidden` write its line.
- Validation uses the `jsonschema` crate (already in `[dependencies]`, `Cargo.toml:149`).
- The names in a contract are flat file names, because `--attach` copies each file flat to
  `files/<key>/<basename>` and refuses a folder (`src/cli/boxes/files.rs`).
- One name may be both `hidden` and under `schema`. Its schema is validated where the file is
  present.
- Every write that puts an entry into a contract status is refused when the entry breaks the
  contract: `add` with that status, `edit --status`, the helper's `add` and `edit`, and `close` to a
  terminal status that the contract lists. The refusal gives the reason. On a clone that lacks a
  hidden file, such a write is refused too, with the line that the file is not on this clone: a
  status that claims the input is complete is set where the input is. This is how "a case is
  `labelled` only when its input is attached" becomes a rule and not prose.

### Templates

A template is a collection folder: `readme.md` and an optional `scripts/` with its tests.
`codescout box new <template> <box>/<collection>` copies it into `docs/boxes/<box>/<collection>/`.
The built-in templates (`src/cli/boxes/templates/`) and the repository templates
(`.codescout/box/templates/<name>/`) take this shape. Two collections that differ only in a value
(the peer's `test-runs` and `uat-runs`) come from one template.

### Migration

- `codescout box migrate` gains one step: it moves each `.codescout/box/scripts/<box>/<collection>/`
  folder to `docs/boxes/<box>/<collection>/scripts/`, and each root verb with its test to
  `docs/boxes/scripts/`. It is a dry run until `--apply`, as today.
- Template bundles in `.codescout/box/templates/` move their verbs and tests into `scripts/`.
- After the binary ships, a repository that still has `.codescout/box/scripts/` is refused by every
  box command with one line that names `codescout box migrate`. This is the same pattern as the
  refusal of `docs/trackers/<lifecycle>/`. No command reads the old place.
- Order: this repository, then `../claude-plugins`, then the other checkouts. Citations of the old
  paths are repointed with `scripts/repoint_files.py` (dry run first).

### What changes in the code (a pointer, not the plan)

- `scripts_rel` and `scripts_dir` (`src/cli/boxes/names.rs`) and `SCRIPTS_DIR`.
- `run_verb.rs`, `open.rs`, `root.rs`, `check.rs`, `new.rs`, `end.rs`, `migrate.rs`, `core.rs`.
- The places that refuse non-markdown files in a box folder (`place()`,
  `src/librarian/lifecycle/layout.rs`) must accept `scripts/` as they accept `files/`.
- `scripts/python-tests.py:27-29` globs `docs/boxes/**/scripts/tests/test_*.py`.
- `tests/test_box_verbs_have_tests.py`, `tests/test_box_verbs_write_only_through_the_door.py`,
  `tests/cli_box.rs`, `src/librarian/lifecycle/relayout/tests.rs`.
- The verb tests load their verb at `Path(__file__).resolve().parent.parent / "<verb>.py"`, which
  still holds after the move. `test_repoint.py` uses `parents[4]`, and the depth of
  `docs/boxes/scripts/tests/` keeps it right. A builder still checks each test after the move.
- `src/cli/py/codescout.py`: the `collection` argument of the writing and reading calls.
- `aim()` (`src/cli/boxes/names.rs`) and `route` / `verb_home` (`src/cli/boxes/on_box.rs`): the
  box verb first.
- `.codescout/harness.md` ("What is committed", "Add a verb", "Making a box") and the prompt
  surfaces that name the old path (`src/prompts/README.md` says which).

## IRON LAW costs

- It adds one readme key (`files`) and one folder name (`scripts`). It removes one place
  (`.codescout/box/scripts/`) and one reserved key (`tests`).
- Rule 1 (simplicity) gains: one place for the code of a box. Rule 3 (known patterns) gains:
  `scripts/` and `sha256sum` and JSON Schema are known to every model.
- Rule 4 (token economy) costs a little: the box view gains a line of box verbs.

## Related work, not in this design

- The `ref` type and checks across collections: the horizon entry
  `2026-11-18-box-to-box-edges-are-relation-lines-in-the-readme`.
- Number and date field types: no entry yet. The peer's `statistics` needs them to sort over time.
- The bug `2026-11-27-commit-new-entries-commits-an-entry-while-its-collection` (entries committed
  before their collection readme).
- Boxes inside boxes: reopen at the trigger in decision 2.

## Left to the builder

- Where a box verb keeps its state, as long as the folder cannot collide with a collection key
  (for example `.codescout/box/state/<box>/.box/`).
- The exact wording of each refusal and of the scope line of `check`.
- Whether `check` validates JSON only, or also YAML files against a schema.
- The order of the tasks, and how the migration of `../claude-plugins` is released beside its
  hooks.

## My calls (please check)

1. Root verbs move to `docs/boxes/scripts/`.
2. `scripts` becomes reserved, and `tests` is freed.
3. At a box key, the box verb comes first, then the one collection that has the verb.
4. A box verb names its target collection with a `collection` argument of the helper.
5. `scripts/` may hold any file; only a `.py` file directly in it is a verb; `place()` skips it.
6. The contract has `statuses`, `required`, `hidden` and `schema`, with flat file names. Every
   write into a contract status is refused when the contract breaks, also on a clone without the
   hidden files.
7. A template stays one collection; box templates are a non-goal.
8. The old verb place is refused after the move, with a pointer to `box migrate`.
