---
anchors:
- src/cli/boxes/templates.rs#read_bundle sha256:280233a0219ad17f8f0d6c1346f4bd16d1e24cdd73cdb7f78724df5d5a2d5dcb
- src/cli/boxes/templates.rs#load sha256:259cff7df005898bb76c3d3d5514447ac01386c27cf059477adf5349b1665080
- src/cli/boxes/templates.rs#take_version sha256:18181cd1586d87350991aff1cc40e6d4a40b72dc79aa2f7e023c7edfd79ed3be
- src/cli/boxes/new.rs#resolve sha256:c94f42a5f998bffab89523d779659072c7d9f309123d391e212baf79ec2a7b0d
- src/librarian/lifecycle/schema.rs#SCHEMA_KEYS sha256:aa636533937b46240805c09b86349a20a285a4be42b8b203617fcec693ff1e13
---

# Box template bundles: a skill or a user brings the shape of a box

> Note (2026-12-09): a bare name in `codescout box new <template> <name>` now makes the collection in the template's default box, and `box new` takes `<box>/<collection>`; see `2026-12-09-box-default-layout-design.md`. The text below records the earlier rule.

**Date:** 2026-11-24
**Status:** design approved 2026-11-24 (approach A; the inbox placed by approach B of "The inbox shape")
**Supersedes:** the "verbs by name, not by copy" direction of
[[2026-11-18-a-box-template-is-a-readme-schema-and-a-list-of-verb-names]]: a bundle copies its verbs,
so the box works without the skill (the user's decision). The rule of
[[2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end]] still holds: it is about
*automatic* creation; `box new <path>` is a call an agent makes, and the copied verbs are reviewed
through the commit.
**Adopts:** [[2026-11-23-an-inbox-template-a-standing-queue-of-raw-observations-each]], as the recon
bundle (part 2).

## Intent

Today the codescout core decides which box shapes exist. It ships three built-in templates
(`issues`, `runtime`, `worklog`, embedded with `include_str!` in `src/cli/boxes/templates.rs`), and a
repository can add or replace one as `.codescout/templates/<name>.md`. A template is only a readme:
the verbs of a box are bound to its key (`.codescout/scripts/<key>/<verb>.py`), so no template can
bring behaviour.

The pressure is concrete. The `codescout-companion:reconnaissance` skill wants a box of its own
design, but it can only borrow `worklog` and teach the make in prose
(`codescout box new worklog recon --title ... --exit-when ...`). Different skills and different users
have different needs. Inverting the control opens that: the author of a skill, a plugin or a
repository defines a box shape, with its verbs, and codescout only reads and copies it.

## Goals

1. A template is a **bundle**: a readme template, the verbs of the box, and the tests of those verbs.
2. A skill or a user gives a bundle to `codescout box new` **by path**, in one call. A name still
   resolves as today (repository template first, then built-in).
3. `box new` **copies** the bundle into the repository. The box alone is enough: an agent without
   the skill (a Codex session, a colleague without the plugin) can use it, read its verbs, change
   them, and copy ideas from them.
4. A box records the **template name and version** it was made from, so a migration knows its
   starting point.
5. The built-in templates become bundles of the same format. The core then holds no special
   template; it only knows how to read a bundle.

## Non-goals

- Codescout does not look for templates in plugin or skill folders. The skill knows where it
  lives and passes the path; codescout stays harness-neutral.
- No live link between a box and its template. A change to a template changes no box that exists,
  as today (`.codescout/harness.md`, "Making a box").
- Codescout does not migrate boxes and has no upgrade verb. The skill owns its migrations.
- No registry, catalogue or marketplace of templates.

## Anti-goals (a failure even if it works)

- A plugin update changes a committed box without a commit.
- A box made from a skill's template that does not work when the skill is not loaded.
- Two template formats kept side by side for good.
- A make that leaves half a box (a readme without its verbs, or verbs without a readme).

## Constraints (verified in the code)

- `templates::load` (`src/cli/boxes/templates.rs:209`) reads repository files through the read
  door; a link that leaves the repository is refused and never read into a committed readme. A
  path-given bundle outside the repository (a plugin cache) is read **by `box new` as an explicit
  argument**, not found by a scan. The existing door (`read_door::for_project`) judges a path
  against the repository root, or the nearest git repository above it (`src/librarian/util.rs:238`
  `door_root`), and refuses every link when there is none. So "a link inside the bundle must not
  leave the bundle" needs a door rooted at the bundle (for example `ReadDoor::new(vec![bundle])`).
- `key-space.toml` already excludes `.codescout/templates` and `src/cli/boxes/templates`, so a
  template folder's `readme.md` takes no key and does not collide with the box it makes.
- `make` (`src/cli/boxes/new.rs:393`) writes the readme through the `doc` door and prints one
  `git add` / `git commit` line naming the readme (and `key-space.toml` when it is uncommitted).
- `box new` has **no** worktree check today (`new.rs` holds no `worktree`): run in a linked
  worktree, it makes the box there. Other box writes are refused only when the write gate is closed
  or the box is batched (`src/cli/boxes/write.rs:601`, `worktree_write_refusal`). The bundle make
  keeps today's behaviour; `--project <main>` stays the way to make the box in the main checkout.
- `doc(create)` refuses every readme key outside `SCHEMA_KEYS`
  (`src/librarian/lifecycle/collection.rs:373`), and a test pins their count
  (`src/librarian/lifecycle/schema.rs:735`). `template_version` must become a schema key, and
  `templates::parse` must refuse it inside a template, as it refuses `template` (`templates.rs:98`).
- The open view (`codescout box <key>`) prints no template name today; `CollectionSchema.template_name`
  (`schema.rs:113`) is parsed and never shown.
- Nothing in `src/` knows the `tests/test_box_<key>_<verb>.py` layout; it is a convention of this
  repository (`harness.md` "Add a verb" step 3, `tests/test_box_verbs_have_tests.py`).
- Existing verb tests start no binary: they load the verb by path with a fake `codescout` module
  (`tests/test_box_frictions_note.py:3`). The gate's light Python lane runs without a built binary
  (`scripts/gate.sh:284`).
- The fifteen core verb names are reserved; a script with a core name never runs (except
  `check.py`, which runs after the core `check`).
- This repository's `tests/test_box_verbs_have_tests.py` wants `tests/test_box_<key>_<verb>.py`
  for each verb. Existing verb tests hard-code their key and path
  (`tests/test_box_frictions_note.py:22`).
- A verb runs with the user's full rights (`harness.md`, "Safety"). A bundle given by path becomes
  repository code once committed.

## Approaches

**A. A template is a folder; `box new` takes a name or a path. (Chosen.)** One format, one call, no
new verb. A repository that wants to reuse a skill's template many times copies the folder into
`.codescout/templates/`; that is a plain file copy. The built-ins become folders of the same format.
Cost: the single-file `<name>.md` format goes away (`adr.md` becomes `adr/readme.md`), with the
tests that plant `.codescout/templates/<x>.md` (`src/cli/boxes/mod.rs:2309`, `open.rs:2081`,
`templates.rs` load tests).

**B. Register, then make (`codescout box template add <path>`, then `box new <name>`).** Rejected:
one new verb, two calls, and a third copy of the readme (skill, repository template, box) that can
drift. A gives the same reuse with a folder copy.

**C. The skill installs the box with its own `install.py`.** Rejected: every skill writes the same
install logic again, there is no common version field, and it breaks the rule that a verb opens no
file for writing (`harness.md`, "Add a verb").

## The design

### The bundle

```
<name>/
  readme.md             # frontmatter + body, exactly today's template file, plus `version: <int>`
  <verb>.py             # optional; each copied to .codescout/scripts/<key>/<verb>.py
  tests/test_<verb>.py  # one per verb; copied to .codescout/scripts/<key>/tests/test_<verb>.py
```

The bundle mirrors the box's scripts folder, with `readme.md` added. So a test finds its verb at
`Path(__file__).resolve().parent.parent / "<verb>.py"` and its key or template name at
`Path(__file__).resolve().parent.parent.name`, the same in the bundle and in the box. Every `*.py` directly in
the bundle is a verb; `readme.md` is the one file that is not copied to the scripts folder.

- The bundle's name is its folder name. `readme.md` is the one required file.
- `version` is a positive integer in the readme frontmatter, read like `lifetime` and `summary`
  (taken out of `extra`, not passed to the box as a template field). A template without `version`
  is version 1, and the answer says so in one line (IRON LAW 6).
- The folder is the one format (my call, after the builder check: anti-goal 3). A `<name>.md` in
  `.codescout/templates/` is listed as broken. With no good `<name>/` folder beside it, the remedy is the
  exact command `git mv .codescout/templates/<name>.md .codescout/templates/<name>/readme.md`, and the
  stray file claims its name. With a good `<name>/` folder beside it, the folder stays the template and the
  stray file is told to be deleted. The repository's own `adr.md` moves to `adr/readme.md` in the same change.

### `box new`

`codescout box new <template> <key> --title "<title>"`, where `<template>` is:

- a **path** (it contains a `/` or starts with `.`): the bundle at that path;
- otherwise a **name**: `.codescout/templates/<name>/`, then the built-in.

The make, in order:

1. **Refuse a name clash.** A bundle given by path whose name is also a built-in or repository
   template is refused, with the remedy "rename the bundle folder". Otherwise a box made from it
   cannot be told apart from one made from the other template, and a migration keyed on name and
   version could rewrite the wrong box (my call).
2. **Read and check everything first, write nothing.** Parse the readme; list the verbs; refuse a
   verb with a core name other than `check`; refuse a verb with no test; refuse a file in the bundle
   that is a link leaving the bundle; refuse when `.codescout/scripts/<key>/` already holds a file of
   the same name, or when a destination test file already exists. Skip `__pycache__` and dotfiles.
   Each refusal names its remedy after a semicolon, as the existing refusals of `new.rs` do.
3. **Copy the verbs and the tests** as plain files. If a copy fails, remove what this make copied.
4. **Write the box readme through the door last**, with `template: <name>` and
   `template_version: <n>` in its frontmatter. The door also writes a catalog row, so the door goes
   last: undo is then plain file removal, and a door refusal removes the copies and leaves nothing
   (anti-goal 4; my call, after the builder check).
5. **Answer** with the readme path, each copied verb by name (so the agent sees what code came in),
   and one `git add` / `git commit` line that names every written path.

### The box key in a copied test

A test that travels in a bundle must not hard-code its key or its box path. It starts no binary: it
loads its verb by path with a fake `codescout` module, as the existing verb tests do (my call). No
text substitution happens in copied code. The test lands inside the box's scripts folder (the user's decision):

```
.codescout/scripts/<key>/
  <verb>.py
  tests/test_<verb>.py   # the key is Path(__file__).resolve().parent.parent.name
```

This becomes a rule of the product, not of one repository: every verb has a test, `box new` refuses
a bundle verb without `tests/test_<verb>.py`, and it works in a repository with no `tests/` folder.
In this repository the verb tests move to the same place, so there is one location (IRON LAW 1):
the 12 verb tests (10 of box verbs, 2 of root verbs `measure` and `repoint`, as `missing_tests` names
them today) move from `tests/test_box_<key>_<verb>.py` to `.codescout/scripts/<key>/tests/test_<verb>.py`
(root verbs: `.codescout/scripts/tests/test_<verb>.py`, so `tests` becomes a reserved box key in
`RESERVED_KEYS`), `tests/test_box_verbs_have_tests.py` checks
the new place, `harness.md` "Add a verb" step 3 says so, and `scripts/python-tests.py` (which globs
only `tests/test_*.py`, line 25) also collects `.codescout/scripts/**/tests/test_*.py`. A bundle's
test reads the key from its folder, so the same bytes pass in the skill's repository and in every
repository that copies it.

### The built-ins

`src/cli/boxes/templates/<name>.md` become `src/cli/boxes/templates/<name>/readme.md`, each with
`version: 1`, embedded as today. They have no verbs. Their tests in `templates.rs` keep their
meaning.

### Migrations

Codescout adds nothing for migrations beyond the `template_version` field. A skill that changes its
bundle ships a migration script and teaches when to run it, with
`codescout py <skill-dir>/migrations/<from>_to_<to>.py`. The script checks `template_version`,
refuses a box at any other version, rewrites the readme through the door and the verbs as files,
and sets the new version. The `template_version` of a box must be readable in one call, so the open
view `codescout box <key>` gains one line with the template name and version (new work: it prints
neither today).

### Documentation to change

`.codescout/harness.md` ("Making a box"), the `NEW_USAGE` text of `new.rs`, the comments in
`key-space.toml`, the doc comments at `src/cli/boxes/mod.rs:36` and `src/main.rs:254`, the test
`src/prompts/mod.rs:2812` (it includes `templates/issues.md`), `tests/test_box_adr_template.py:6`
(it names `.codescout/templates/adr.md`), and the `box new` list (it lists named templates only; a path-given bundle is not
listed, because it is not registered anywhere).

## Decision record

**Decision:** A box template is a folder bundle (readme, verbs, tests, version) that `box new` reads
by name or by path and copies into the repository; the box records its template name and version.
**Context:** Skills need box shapes of their own; boxes must teach their own use without the skill;
codescout serves several harnesses.
**Alternatives considered:** B (register then make) and C (skill-side installer), rejected above.
**Consequences:**
- now easier: a skill ships a whole box in one call; users design boxes; built-ins are no longer
  special.
- now harder: `box new` writes several files and must undo a partial make; a bundle's tests must
  find their key at run time; the repository takes on code it did not write.
**Change scenarios absorbed:** a skill changes its box design (migration keyed on
`template_version`); a repository customises a skill's box (it owns the copy); a new harness uses the
same skill (no harness path in codescout).
**Revisit-when:** a second skill ships a bundle and its needs differ from recon's; a second user of
the inbox shape appears (move it to the built-ins or a shared repository); someone asks for a
user-level templates folder; or a migration needs codescout's help to rewrite verbs or move a box.
**Confidence:** medium. The format and the copy model are high; how a copied test finds its key is
the least proven part.

## IRON LAW costs

CLAUDE.md asks a design that adds a surface, a mode or a format to name the laws it costs. This design adds a mode (the path form), a format (the bundle), a schema key and one line in the open view. The final review of the branch gave these verdicts.

1. **Simplicity: small cost, worth it.** The path form is a second way to name a template, beside the name. It is not a second method: a name is a registered folder, a path is not. The alternative, register and then make, costs a verb and two calls. The change also leaves one template format and one test location where the repository had a file format and a `tests/` layout.
2. **Natural for an agent: small cost.** `./recon` is what an agent guesses. A bare folder name that no template has is read as the folder `./<name>` when the working directory holds it with a `readme.md`, and the answer says so in one line (`read ./<name> as the template folder`). A template of that name always wins, and a broken entry of that name always refuses; the cost is that a mistyped template name equal to a folder of the working directory is read as that folder, and the make can be undone.
3. **Known patterns: no cost.** Name versus path is the shell's own rule. A bundle is a package with a `tests/` folder. The copy is scaffolding, and the undo is a rollback.
4. **Token economy: small cost.** Every box that carries `template:` gains one line in its open view, about 25 bytes. `NEW_USAGE`, the "Making a box" section and the answer of `box new` grew. Each stays short.
5. **Few turns: no cost.** One call makes the box, its verbs and their tests.
6. **Lenient: a real cost, in two places.** (a) A readable `<name>.md` is refused: the folder is the one format (anti-goal 3). The refusal gives the exact `git mv` command, or, when a good folder of that name exists, tells the agent to delete the file. (b) Any link among the folders of the copy is refused, because the make can neither vouch for nor undo a write through it. The law also holds in three places: a missing `version` is taken as 1, and the answer says so in one line; a template folder without `readme.md` is listed as broken, with the remedy, and claims its name; and a bare folder name is read as the folder (law 2).
7. **Known by name: small cost.** Part of the harness text lists steps where a goal and a done-condition would do.

Decisions of the operator on 2026-11-24 ("alege tu"; made on law 6 and on the negative-result rule), both built: a template folder without `readme.md` (or with `README.md`) is listed as broken, with the remedy, and claims its name, so that `box new <name>` does not say only "no template named"; and a bare name that no template has is read as the folder `./<name>` when it holds `readme.md`, with one line that says so. A folder whose name starts with `.` is never listed.

## Sharing

Sharing needs no codescout feature. A team keeps its templates in a git repository and makes a box
with `codescout box new ~/team-templates/<name> <key>`; a repository commits a template as
`.codescout/templates/<name>/`, and every clone gets it by name. No user-level templates folder
(`~/.config/codescout/templates/`) for now: it would add a source and a resolution order only to type
a name in place of a path. Revisit when someone asks for it.

## The inbox shape (part 2, in `claude-plugins`)

**Approaches considered:** (A) `inbox` as a fourth built-in, with recon's bundle on top of it;
(B) the inbox shape ships first as the recon skill's bundle, and the core stays at three built-ins;
(C) add the kinds `friction` and `win` to `runtime` and let recon file there. **Chosen: B.** A grows
the core and makes two inbox shapes; C gives the skill no design of its own, which is the reason for
this change. B follows the inbox entry's own build trigger ("build the template when a second skill
needs a domain inbox"): when a second user appears, the shape moves into the built-ins or a shared
template repository, with evidence.

`codescout-companion:reconnaissance` ships `templates/recon/`, version 1, from the inbox entry's
sketch: `lifetime: ledger`, `singleton: false`, `commit: new-entries`, `stale_after: 30d`, kinds
`friction`, `win`, `lesson`, `idea`, `question`, `residual`, a `topics` field, statuses `open`, then
`done | promoted | dropped`. The skill replaces its `box new worklog recon ...` prose with
`codescout box new <skill-dir>/templates/recon recon --title "Reconnaissance log"`.

**Migration and its risk.** A repository's existing `recon` box was made from `worklog`: a stream at
`docs/trackers/streams/recon/` (this repository holds one, with one entry). Its kinds and statuses
are a subset of the recon bundle's, so the entries stay valid; but a ledger lives under
`docs/trackers/ledgers/`, so the migration **moves a folder**, and every citation of it must be
repointed and the catalog rows grafted. The part 2 plan must find the existing move route
(`codescout box repoint`, `doc` graft) before it writes the script; if none fits, the migration
keeps the box a stream and changes only the readme.

Part 2 is a separate plan, after part 1 (this repository) lands.

## Left to the builder

- How the built-in folders are embedded (per-file `include_str!` is enough; no new dependency).
- The exact wording of refusals and notes, under the existing `new.rs` style.
- Where `box new`'s undo lives and how it is tested (it must be tested: a make that fails after the
  readme is written leaves nothing behind).
