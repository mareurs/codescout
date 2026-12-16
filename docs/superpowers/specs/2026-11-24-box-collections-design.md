---
anchors:
- src/librarian/lifecycle/address.rs#Address sha256:9097b9dfe78687d75d675bb75aab32bc8e950f45fc508f5eb118073b0cfddeca
- src/librarian/lifecycle/address.rs#parse_target sha256:aaa8a107af4ac754d6ab2b999e5d5a12166131e9f1f684a8e6be3122091940cc
- src/librarian/lifecycle/layout.rs#place sha256:8ca4c387dca62cd0ad4e6eaa86b5d3f84d41873097dbb71c2d00086409720203
- src/librarian/lifecycle/relayout.rs#plan_relayout sha256:d7a4a5613dd4d54d5e59726f559a44c32b75b49a2577072432cc40d022c1d0df
---

# Box collections: a box is a folder of collections, and lifetime is a property

> Note (2026-12-09): a bare name in `codescout box new <template> <name>` now makes the collection in the template's default box, and `box new` takes `<box>/<collection>`; see `2026-12-09-box-default-layout-design.md`. The text below records the earlier rule.

Status: approved by the operator on 2026-11-24. Corrected the same day after the plan's
reconnaissance: readme keys (section "Names and keys"), release order, and the constraints.
Origin: [[2026-11-24-one-box-holds-several-ledgers-and-streams-runtime-takes]] (horizon), and a
brainstorm with the operator on 2026-11-24.
Rests on: `docs/superpowers/specs/2026-11-24-box-template-bundles-design.md` (template bundles), and
the branch `feat/box-dir-20261124` (commit `3ada4a435`: verbs, templates and state move under
`.codescout/box/`). This design is written against that branch's paths, and that branch lands first.

## Intent

Today one box is one collection: one key, one folder `docs/trackers/<lifecycle>/<key>/`, one
readme, one flat schema. The operator wants a box to **compose** several collections, each with its
own lifecycle, statuses, verbs and self-management, so that one subject (for example the runtime
ledger with its residuals and its recon log) lives in one place and an agent has one model to keep
in mind. A collection template (for example an inbox) must be usable in any box under its natural
name.

The word for the part is **collection**. It is the code's own word (`kind: collection`,
`CollectionSchema`, `load_collection`) and the MongoDB model an agent knows: a database holds
collections, each with its own schema validator, and a collection is named `db.collection`. A box
plays the database.

The operator's three reasons for the chosen layout (approach B below):

1. Everything of a subject sits in one folder. That is clearer for an agent than a declaration in
   one place and the data in others.
2. After one correct migration, an agent has less to remember.
3. A lifecycle is a property, not a location. The same holds for "ended" and "archived".

## What exists (measured 2026-11-24)

- **The same kind name means different things in different boxes.** In codescout, `decision` is
  declared by 5 collections, `friction` by 4, `residual` and `script` by 3 each. A `friction` in
  `frictions` has 7 statuses (`inbox`, `fixing`, `fixed-verified`, ...); in `recon` it has 4. The
  12 collections of codescout have 12 different status sets.
- **Most verbs already find their box at run time.** The helper `codescout.box.key()`, `.dir()`
  and `.state_dir()` (`src/cli/py/codescout.py:602-612`) reads the variables that `run_verb_with`
  sets; verbs call it 13 times. Two verbs bind their key in code: `frictions/note.py:40` and
  `albert-feedback/file.py:32` ([[2026-11-24-box-verbs-hard-code-their-own-box-key-so-a-verb-cannot-run]]).
- **Moves between sibling boxes are rare so far**: 6 `**Promoted to:**` lines and 4
  `**Grown from:**` lines under `docs/trackers`.
- **Data to migrate:** codescout has 12 live collections (8 ledgers, 4 streams, 0 temp) with 430
  `.md` files; claude-plugins has 6 collections with 56 files; `mirela/backend-kotlin` has 1
  (`docs/trackers/ledgers/clients/`, 11 tracked files). 0 entries sit in an `archive/` folder and 0
  collections are archived.
- **Citations of the old paths:** 2166 lines in 454 files of codescout (88 files in `src/`, 207 in
  `docs/` outside `docs/trackers`), and 84 lines in 42 files of claude-plugins.
- **Collections cited by key:** 23 citations in 13 files of codescout (15 `[[runtime]]`, 8
  `[[horizon]]`). `src/cli/boxes/root.rs:229` tells agents to write `**Grown from:** [[<key>]]`.

## Goals

1. A **box** is a folder that holds one or more **collection** folders, and a readme that says what
   the box is for.
2. A collection is addressed as `<box>/<collection>`; the pair is unique. The bare `<collection>`
   works wherever it is unique.
3. A collection carries its lifetime (`ledger` or `stream`) and its end (`ended: <date>`) as
   readme properties. An entry carries `archived` as a property. No folder encodes a state.
4. `codescout box <box>` shows every collection of the box; every core verb works on a box and
   reaches the right collection, or refuses and names the call that would work.
5. Every `codescout box <collection>` call an agent knows today keeps working after the migration.
6. One command migrates any repository from the old layout, with a dry run, loses nothing, and can
   run again to take in entries that a late branch brings.
7. Code outside codescout never builds a tracker path; it asks codescout.

## Non-goals

- **A move that keeps the key between collections.** `promote` keeps its meaning (a new entry in
  the target, the source closed as `promoted`). With 6 promotions measured, a second move verb has
  no traffic yet. Revisit after the box view has been used for a month.
- **Box-level verbs.** Verbs belong to collections. A box has no scripts of its own until two boxes
  need the same cross-collection verb.
- **Box templates.** `box new` makes a collection from a template, as today. A template that makes
  a whole box of several collections waits for a second user.
- **The legacy content of `docs/trackers/`** (the 50 flat files, `archive/`, `issue-clusters/`,
  `frictions/`, the two flat files of `temp/`, ...). It stays where it is; this design neither reads
  nor moves it.
- **The rest of the work in claude-plugins.** Part 2, a separate plan, except the two hooks that
  must change before the release (section "Release order").

## Anti-goals (a failure even if it works)

- Two layouts read side by side for good.
- A `place` that must read a file to classify a path.
- A migration that leaves a dead path citation that its dry run did not report.
- A plugin hook that stops working in silence because a path changed. Two are measured:
  `codescout-companion/hooks/subagent-guidance.mjs:47` (`existsSync` on
  `docs/trackers/ledgers/bugs/readme.md`) and `codescout-companion/hooks/hot-view.mjs:7,29`
  (`LIFECYCLE_DIRS = ['ledgers', 'streams', 'temp']`, joined under `docs/trackers`; it fails open, so
  the SessionStart hot view goes empty).
- An agent who must learn a second way to file an entry.
- One sign with two meanings in a parser: `/` already means "another repository" in a citation
  (`[[repo/key]]`), so the box address never enters the citation grammar.

## Constraints (verified in the code, 2026-11-24)

- **The path shape is read in several places, not one.** `place`
  (`src/librarian/lifecycle/layout.rs:108`, 58 references in 18 files) classifies one path and is
  pure. Besides it, these build or walk the lifecycle folders directly:
  `live_dirs` (`src/librarian/lifecycle/collection.rs:167`, used by every `load_collection`),
  `live_keys` (`src/cli/boxes/names.rs:168`), `box_dirs` (`src/librarian/lifecycle/anchored.rs:61`),
  `door_input` and `check_box_is_free` (`src/cli/boxes/new.rs`), `src/cli/boxes/end.rs`,
  `src/cli/boxes/open.rs`, `collection_dir` (`src/cli/trackers.rs:1111`) and
  `src/librarian/tracker_migration/plan.rs:165`. (A builder-check review found these; the first
  draft of this document claimed `place` was the only one.)
- **The lifecycle from the path has these readers:** `tree.rs:229` and `tree.rs:235`
  (`LifecycleTree::build` passes `placement.lifecycle` to `parse_schema`), `collection.rs:348`,
  `naming.rs:142` (`archive_rel_path` builds the archive path from `lifecycle.dir_name()`),
  `create_lifecycle.rs:495` (`collection_readme`), and `templates.rs:155`
  (`lifetime.lifecycle().unwrap_or(Lifecycle::Temp)`).
- **The lifecycle folders are also a namespace marker.** `docs/trackers/` holds content that is not
  a collection: in codescout `archive/` (101 files), `issue-clusters/` (24), `frictions/` (20, among
  them `entry-template.md`, which `frictions/note.py` reads), `albert-feedback/` (with a
  `readme.md`), four more folders and 50 flat files; claude-plugins has `archive/`, `frictions/` and
  34 flat files. A pure `place` cannot tell a box folder from these if boxes sit directly under
  `docs/trackers/`.
- **`TRACKERS_DIR`** (`layout.rs:12`, `"docs/trackers"`) is one constant, read in 13 files.
- **Document keys.** A key matches `^[a-z0-9]+(-[a-z0-9]+)*$` (`src/librarian/identity/key.rs:5`);
  it holds no `/` and no `.`. A `readme.md` takes the key of its folder (`key_of`, `key.rs:139-144`).
  The key-space gate (`src/librarian/identity/gate.rs`, run by `scripts/pre-commit-key-space.sh`)
  refuses two documents with one key. `.codescout/key-space.toml` already excludes template folders
  for this reason. So two readmes under `docs/boxes/` with the same folder name would collide.
- **The citation grammar uses `/` for the repository:** `[[repo/key]]`
  (`src/librarian/tools/doc_ref.rs`).
- **The box key is the collection key in 31 `load_collection*` calls in 12 files of
  `src/cli/boxes/`** (a regex count; it may include a few test lines).
- **Two lifetime enums exist.** `Lifecycle` (`layout.rs`: `Ledger`, `Stream`, `Temp`, from the
  path) and `Lifetime` (`templates.rs:40`: `Scratch`, `Stream`, `Ledger`, from a template's readme,
  read by `take_lifetime`). `Lifetime::Scratch` is a box outside git. `Lifecycle::Temp` has 0
  collections in the three repositories.
- **`SCHEMA_KEYS`** (`schema.rs:239`) holds 17 keys; a test pins the count and order
  (`schema.rs:744`).
- **Entry identity is the key, the file stem.** A move that keeps the file name keeps every
  `[[entry-key]]` citation. A path citation breaks. A 16-hex id of the old catalog is derived from
  the absolute path (`artifact_id_from_abs`, `src/librarian/ids.rs:17`, called at
  `src/librarian/tools/doc_ref.rs:539`); whether old hex ids still resolve after a move is not
  verified (see "Left to the builder").
- **Verbs and state** live under `.codescout/box/scripts/<key>/` and `.codescout/box/state/<key>/`
  on `feat/box-dir-20261124`; a verb's tests sit in `.codescout/box/scripts/<key>/tests/`, root
  verbs at `.codescout/box/scripts/<verb>.py`, and `tests` is a reserved key.
- **`codescout trackers`** (flat tracker to collection) writes into
  `docs/trackers/<lifecycle>/[archive/]<key>` (`src/cli/trackers.rs:1111-1119`,
  `tracker_migration/plan.rs:165`), and its mapping accepts only `ledgers|streams|temp`
  (`tracker_migration/mapping.rs:257`). The `migrating-trackers` skill drives it; 50 flat trackers
  remain.
- **The repoint verb is a repository script** (`.codescout/box/scripts/repoint.py`); no other
  repository has it ([[2026-11-24-release-gap-a-repository-that-adopts-boxes-cannot-get]] records the
  same gap for `harness.md`).
- **There are 50 worktrees and 66 branches** (builder-check count); a branch may add an entry under
  an old path after the migration commit.
- **`SCHEMA_KEYS` is a fixed-size array** (`[&str; 17]`); a new key changes its type and the pinned
  test. **`templates::parse`** (`templates.rs:120`) removes `lifetime` with `take_lifetime` before it
  checks the schema keys.
- **`record.rs:239` `changed_files`** looks for an entry moved to `archive/` through
  `archive_rel_path`; with archive as a property that branch goes.
- **Nothing in `src/` runs `git mv`**; the closest helper is `move_dir` (`src/cli/boxes/end.rs:350`),
  which takes the rename as a closure. **No Rust code rewrites path citations**; the Rust rewriters
  (`tracker_migration/rewrite.rs:72`, `mv.rs:194`) rewrite `[[key]]` citations only.
- **The derived index refreshes when it is read** (`open_fresh`, `src/librarian/derived/reader.rs:81`);
  no command rebuilds it.
- **`tracker_migration::mapping::Target`** (`mapping.rs:76`) is `deny_unknown_fields`, with
  `lifecycle`, `key`, `archived`, `existing`.
- **`codescout box --json`** lists `collections` as `{key, lifecycle, hot, problem, unread,
  summary}`, with no `dir`; `codescout box <key> --json` has `hot_view.dir`.

## Approaches

**A. The box is a declaration; collections stay where they are.** A file lists the collections of a
box; no data moves. Rejected by the operator: the box and its collections would live in different
places, and the lifecycle folders would stay.

**B. The box folder holds the collection folders. (Chosen by the operator.)** Lifetime moves from
the path into the readme. Costs a one-time migration of every collection and its citations; buys
one place per subject and no move when a state changes.

**C. One collection lists the others as `parts:`.** Rejected: one collection would be both a box
and a collection, and the box view would mix its own entries with the parts.

Within B, the layout:

- **i. Every collection lives in a box (chosen).** The path always has the same depth, and `place`
  stays a pure function of the path.
- **ii. A collection may also stand alone at the top.** Rejected: `docs/boxes/x/y/z.md` would read
  as an entry of collection `y` in box `x`, or as an entry in a sub-folder of the lone collection
  `x`; `place` would have to read readmes to decide.
- **Amendments.** 2026-12-15, decision i: a box holds groups of collections at any depth
  (`docs/boxes/harness/evals/context-miner/`, addressed `harness/evals/context-miner`). Decision i
  becomes: the collection of a file is its parent folder; a group folder holds no readme. `place`
  stays a pure function of the path. Cause and decisions:
  `docs/boxes/quality/bugs/2026-12-15-a-box-cannot-hold-a-folder-of-collections-an-address-has-one.md`.

Within B, the name of a collection:

- **Composed address `<box>/<collection>` (chosen by the operator).** The pair is unique; the bare
  name works where it is unique. Two boxes can each hold an `inbox`. It is the Kubernetes
  `namespace/name` and MongoDB `db.collection` pattern.
- **Collection names unique in the repository.** Rejected: an inbox template could be used once per
  repository under its natural name, which defeats composition.
- **A box may share its key with one collection, with flat keys.** Rejected: `key_of` gives both
  readmes the same key, and the key-space gate refuses it.

"Usable outside a box" holds at the level of the definition: a collection template (a bundle) can be
used in any box of any repository.

## The design

### Layout

```
docs/boxes/
  <box>/
    readme.md                 # kind: box
    <collection>/
      readme.md               # kind: collection, lifetime: ledger | stream
      <entry-key>.md
```

- **The root is `docs/boxes/`.** It gives the new layout its own namespace, so the legacy content
  of `docs/trackers/` cannot be mistaken for a box, and the path says the word the CLI says. The
  constant `TRACKERS_DIR` becomes `BOXES_DIR = "docs/boxes"`.
- **`place` reads the path only.** Below `docs/boxes/`: `<box>/readme.md` is a box readme;
  `<box>/<collection>/readme.md` is a collection readme; `<box>/<collection>/<key>.md` is an entry.
  Any other shape is a placement error (a file directly in a box folder, a folder below a
  collection). `Placement` loses `lifecycle` and gains `box`.
- **Every function in the constraint list that walks the lifecycle folders** goes through one new
  function that lists the collections under `docs/boxes/` with their addresses, so the walk is
  written once.

### Names and keys

- **A box key** is a plain name, unique among boxes.
- **A collection's address** is `<box>/<collection>`, unique. The collection name is a plain name,
  unique within its box.
- **The bare collection name** resolves when exactly one box holds a collection of that name. When
  two do, every command refuses and lists the addresses. A write never guesses its target.
- **A box name and a collection name may be equal** (`bugs/bugs`): the address tells them apart.
  `codescout box bugs` opens the box when a box has that key.
- **A box readme takes the key `<box>`; a collection readme takes the key `<box>-<collection>`.**
  This is one rule in `key_of` for folder indexes below `docs/boxes/`. Every readme keeps a key, so
  the key-space gate and the nearest-index ownership of entries are unchanged. (An exclusion of
  `docs/boxes/**/readme.md` in `key-space.toml` does not work: `partial_exclusions`,
  `src/librarian/identity/gate.rs:197-211`, refuses a folder whose readme is excluded while documents
  below it are inside the key space.) Two `inbox` collections get the keys `quality-inbox` and
  `runtime-inbox`. A join that collides (box `a-b` with collection `c`, box `a` with collection
  `b-c`) is a duplicate key that the gate refuses at commit, so it is never silent.
- **Two spellings, one collection:** the CLI address `runtime/residuals` and the document key
  `runtime-residuals`. The open view prints both. The address never enters the citation grammar.
- **Entries keep flat, dated keys, unique in the repository.** Every `[[entry-key]]` citation stays
  valid.
- **The 23 collection citations** (`[[runtime]]`, `[[horizon]]`): `migrate` rewrites each old
  collection key to the new readme key (`[[horizon]]` becomes `[[knowledge-horizon]]`); a citation
  of a key that is now a box key (`[[runtime]]`) is left, because it resolves to the box readme.
  `root.rs` stops telling agents to write `**Grown from:** [[<key>]]` with a collection key and
  names the readme key instead.

### The box readme

```yaml
---
kind: box
title: Runtime
summary: The root ledger and the logs of the work in progress.
---
```

- `title` and `summary` (one line, shown in the root view) are the only keys. The body says what
  the collections are for and how they relate.
- **The folders are the list of collections.** The readme does not list them (IRON LAW 1).
- A box with no collection is a problem that `check` reports.

### The collection readme

Today's readme, with two keys added to `SCHEMA_KEYS`:

- `lifetime: ledger | stream`. Required. `parse_schema` reads it from the frontmatter and no longer
  takes a lifecycle argument. `exit_when` stays required for a stream and refused for a ledger. A
  template already spells this key (`take_lifetime`); the two readings become one.
- `ended: <date>`. Allowed only on a stream. `codescout box <collection> end` writes it instead of
  moving the folder to `archive/`. An ended collection is left out of the hot view and the root
  view's counts; `list --all` still shows it.

An entry's archive state becomes the frontmatter key `archived: <date>`; the `archived` column of
the table reads it instead of a folder. 0 entries are archived today, so no entry moves.

The two enums become one: `Lifetime { Ledger, Stream }`. `Lifecycle::Temp` goes, and so does
`Lifetime::Scratch`: no built-in or repository template declares `lifetime: scratch`, and
`door_input` refuses it. A template's `lifetime` stops being a template-only key: `templates::parse`
leaves it in the readme keys it validates, because it is now a schema key.

### Verbs

- A verb belongs to one collection and lives at `.codescout/box/scripts/<box>/<collection>/<verb>.py`,
  with its tests in `.../<collection>/tests/`, and its state at `.codescout/box/state/<box>/<collection>/`.
  The extra level stops two `inbox` collections from sharing a folder. Root verbs stay at
  `.codescout/box/scripts/<verb>.py`; a box key may not be `tests` or a root verb's name.
- `CODESCOUT_BOX_KEY` carries the address `<box>/<collection>`; `CODESCOUT_BOX_DIR` and
  `CODESCOUT_BOX_STATE` are unchanged in meaning. The helper `codescout.box` gains `box()` and
  `collection()`. The `collection` argument of the door (`codescout.doc.create(collection=...)`)
  takes the address or a unique bare name.
- A bundle verb's test finds its collection as `Path(__file__).resolve().parent.parent.name` and its
  box one `.parent` further up; `copy_bundle` and `check_destinations` (`new.rs`) walk one level
  more.
- The two verbs that bind their key in code (`frictions/note.py:40`, `albert-feedback/file.py:32`)
  take it from `codescout.box.key()`, and a test runs one verb under two addresses. Help and refusal
  text is built from the address.

### The CLI

`codescout box <target> [<verb>]`, where `<target>` is a box key, an address `<box>/<collection>`,
or a bare collection name:

- **An address or a bare collection name** works as today, on that collection. Its open view gains
  one line: `in box <box>`.
- **A box key** opens the box view. A box of one collection prints that collection's view under one
  box line, so a migrated repository reads the same as before.

The core verbs on a box key:

| Verb | On a box |
|---|---|
| `add` | Files in the one collection that declares `--kind`. With no `--kind`, a box of one collection takes it. When two collections declare the kind (`residual` in `runtime` and `residuals` is a real case), it refuses and prints `codescout box <box>/<collection> add` for each. |
| `list`, `find`, `check` | Run over every collection; each row names its collection. |
| `show`, `now`, `edit`, `close`, `supersede`, `reaffirm`, `timeline`, `decisions` | Take an entry key, which is unique, and find the entry in any collection of the box. |
| `promote` | Unchanged; `--to` takes an address or a unique bare name. |
| `end` | Needs a collection: on a box of several collections it refuses and names them. |
| `help` | The card, plus one line per collection with its kinds. |

An own verb on a box key runs when exactly one collection of the box has it; when two have it, the
call refuses and names `codescout box <box>/<collection> <verb>` for each.

### The root view

One line per box. A box of one collection keeps today's line (since 2026-12-11, unless its readme has a `summary:`: then it prints as a group of one, see `2026-12-09-box-default-layout-design.md`). A box of several collections prints
its line, then one indented line per live collection:

```
runtime (box) 3 collections  The root ledger and the logs of the work in progress.
  runtime (ledger) 8 hot
  residuals (stream) 20 hot
  recon (stream) 1 hot
```

Amended 2026-12-16: every box keeps its line. When the lines pass the 4,000-byte cap, the
collections give way first: a box names them on one line, then names fewer of them
(`a, b, and 4 more`), then none, and the view adds `all collections of a box: codescout box <box>`.
A box line is dropped only when one line per box does not fit (`… N more boxes`). Before this, the
view dropped whole boxes from the end of the address order, so on this repository `quality` and
`runtime` were not listed.

### `box new`

`codescout box new <template> <box>/<collection>`, or `codescout box new <template> <name>`:

- With an address, the collection is made in that box. A box that does not exist is made too, with
  the title taken from its key, and the answer says so in one line (IRON LAW 6).
- With a bare name, the box and the collection both take that name (a box of one).

Every other behaviour of the template bundles design stays: the copy of verbs and tests, the
refusals, the undo.

### The old layout

A repository that has a **collection readme**, or any other `.md` file (an entry a late branch
filed), directly in a `docs/trackers/{ledgers,streams,temp}/<key>/` folder gets one line from
every box command, and nothing else runs:
`NOT DONE — the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first`.
Flat files in those folders (the two in `docs/trackers/temp/`) do not trigger it. There is no
reading of both layouts.

### `codescout box migrate`

A command of the binary, so it works in every repository (the repoint verb does not ship).

- **Input:** an optional mapping, as a JSON file with two keys: `boxes`, box to collections, and
  `skip`, the path prefixes whose files are never read
  (`{"boxes": {"runtime": ["runtime", "residuals", "recon"], "quality": ["bugs", "frictions"]}, "skip": [".codescout/audit/", "docs/research/data/", "src/", "tests/"]}`).
  `skip` defaults to `[".codescout/audit/", "docs/research/data/"]`. A collection that `boxes` does
  not name becomes a box of one with its own name. The mapping is kept in
  `.codescout/box/migrate.json` after the first apply, so a later run uses it.
- **Dry run by default.** It prints every folder move, every readme change and every citation it
  would rewrite, per file, and the citations it cannot rewrite (a relative link, a path in
  frontmatter, a path built with `Path` joins in code).
- **What `--apply` does:** moves each collection folder with `git mv` to
  `docs/boxes/<box>/<collection>/`; writes `lifetime:` from the old lifecycle folder into each
  readme; writes each box readme (the title from the key, the summary from the first collection's
  readme when it has one); moves each collection's verbs and state to the nested folders; rewrites the
  citations in scope (below); rebuilds the derived index. It never commits; it prints the commit
  line, like the other box writes.
- **Idempotent, so a late branch is not a problem.** A run after the first one finds entries that a
  merged branch left under an old collection folder (with no readme there any more), moves them into
  the collection the kept mapping names, and rewrites their citations, paths and old collection
  keys (`[[bugs]]` to `[[quality-bugs]]`, except a key that a box or a document holds). Entry files
  (`files/<entry>/`, `.hidden/<entry>/`) move with their collection. A second run with nothing
  new prints that nothing is left to do.
- **Citations in scope:** every tracked text file, including `docs/issues/`, `docs/superpowers/`
  and the trackers, because agents follow those links. Out of scope, and listed by the dry run:
  recorded evidence (`.codescout/audit/*.jsonl`, data under `docs/research/data/`), and the files
  of the codescout source tree (`src/`, `tests/`), which hold made-up fixture paths such as
  `docs/trackers/ledgers/l/...` (`src/cli/hot_view.rs`); in codescout those change by hand in the
  code commits.
- **Proof:** a second dry run after `--apply` reports nothing to do; `codescout box check` on every
  box is clean; the entry count per collection is the same before and after.
- **Undo before the commit:** the tracked moves are `git mv`, so `git restore --staged . && git checkout -- .`
  puts every tracked file back. It leaves behind: the copies at the new paths, now untracked
  (`docs/boxes/`, the nested verb folders, the box readmes, a new `.codescout/box/migrate.json`),
  which `git clean -fd docs/boxes .codescout/box/scripts` removes (run it with `-n` first); the
  untracked files the run moved by rename (the state folders, `.hidden/` folders, untracked
  entries), which exist only at their new paths, so move them back by hand before any clean; and,
  after a run that stopped, its record `codescout-migrate.progress` in the git folder
  (`git rev-parse --git-path codescout-migrate.progress`): remove it too, or a later `--apply` at
  the same `HEAD` takes the changes in the paths it names as its own.
- **The record of a stopped run** lives in the checkout's git folder, so no commit carries it and
  each linked worktree has its own. It names the `HEAD` it belongs to and is written as a temporary
  file and a rename. A rerun refuses, in one line, a record it cannot read or one of another `HEAD`.

### `codescout trackers`

It keeps its job (a flat tracker becomes a collection) and writes into
`docs/boxes/<box>/<collection>/`. Its mapping's target takes a box and a lifetime in place of the
lifecycle folder, and `archived` becomes `ended`. The `migrating-trackers` skill in claude-plugins
changes with it (part 2).

### Code outside codescout

The open view's `--json` already carries `hot_view.dir`. The JSON gains `box`, `address` and `dir`
at the top level, and `codescout box --json` lists every box and collection with its `dir`. That is
the one way for a hook or a skill to find a box. `harness.md` states the rule: code outside
codescout never builds a tracker path.

### Release order

1. `feat/box-dir-20261124` lands in `experiments` (done: `12a6b5e52`). Its owner asks that the
   binary is not rebuilt until the claude-plugins Stop hook branch `feat/hook-box-dir-20261124` is
   installed.
2. **codescout release A:** each item of `collections` in `codescout box --json` gains `dir` and
   `hot_cap` (additive; today an item is `{key, lifecycle, hot, problem, unread, summary}`).
3. **claude-plugins, before release B:** `subagent-guidance.mjs` asks `codescout box bugs --json`
   (`shown`; about 70 ms, it works with the current binary), and `hot-view.mjs` takes the
   collections with `hot_cap` and their `dir` from `codescout box --json` (about 190 ms, release A
   and later). Neither builds a tracker path any more.
4. **codescout release B:** the new layout, `migrate` and the old-layout refusal.
5. `codescout box migrate`, then `--apply`, in each of the three repositories: codescout,
   claude-plugins and `mirela/backend-kotlin`, right after the update.
6. Part 2 does the rest of claude-plugins.

### The grouping of this repository's collections

This is the operator's call, given to `migrate` as its mapping. A proposal, from the measured kinds
and the horizon entry:

| Box | Collections |
|---|---|
| `runtime` | `runtime`, `residuals`, `recon`, `work-streams`, `context-migration` |
| `quality` | `bugs`, `frictions`, `albert-feedback` |
| `knowledge` | `adr`, `laws`, `debug`, `horizon` |

## Decision record

**Decision:** A box is a folder `docs/boxes/<box>/` with a box readme; every collection lives in a
box at `docs/boxes/<box>/<collection>/` and is addressed `<box>/<collection>`, or by its bare name
where that is unique; lifetime, end and archive are readme or frontmatter properties, not folders.
**Context:** The operator wants composable collections that a template can drop into any box under
its natural name, one place per subject, and lifecycle as a property.
**Alternatives considered:** A (declaration, no move: the box and its data in two places), C (one
collection lists the others: a collection that is also a box), B-ii (lone collections at the top:
`place` would read files), boxes directly under `docs/trackers/` (the legacy content there would
read as boxes), repository-unique collection names (an inbox once per repository), flat keys with
a shared box and collection key (the key-space gate refuses it).
**Consequences:**
- now easier: a stream becomes a ledger, or ends, without a move or a broken citation; a subject
  gains a collection with one folder; an agent finds a subject under one path; one collection
  template serves many boxes under one name.
- now harder: a migration of 497 files and about 2250 citation lines over three repositories; one
  more folder level for a box of one collection and for its verbs; a collection has two spellings
  (the address `box/collection` and the key `box-collection`); ended streams stay in place, so a `grep`
  over `docs/boxes/` sees them.
**Change scenarios absorbed:** a stream becomes a ledger; a stream ends; a subject gains a
collection; the same template goes into a second box; a collection moves to another box (one
folder move, entry keys kept); the path layout changes again (plugins ask codescout).
**Revisit-when:** ended streams make search noisy; a box passes about ten collections; two boxes
need the same cross-collection verb; the move-keeping-the-key need appears in use.
**Confidence:** medium. The layout and the address are sound; the cost is spread over the nine
places that walk the old folders, and the risk is in the migration of citations.

## IRON LAW costs

1. **Simplicity: a real cost, worth it.** A second level (box above collection) and an address of
   two parts. The level replaces the lifecycle level, so the depth of the data path does not grow;
   the verbs' path grows by one.
2. **Natural for an agent: no cost.** Every `codescout box <collection>` call keeps working where
   the name is unique; the path says `boxes`, the word of the CLI.
3. **Known patterns: no cost.** `db.collection`, `namespace/name`; state as a property, as in any
   document store.
4. **Token economy: small cost.** A box of several collections adds one line per collection to the
   root view; a box of one adds nothing. The open view of a collection gains one line.
5. **Few turns: small cost.** An ambiguous `add` or bare name costs a second call; the refusal
   names it.
6. **Lenient: small cost.** The old layout is refused, with the exact command; `box new` makes a
   missing box and says so.
7. **Known by name: no cost.**

## Part 2 (claude-plugins, a separate plan)

After this lands, apart from the two hooks of the release order: run `codescout box migrate` there;
fix `BUGS_BOX_DIR` in `.codescout/box/scripts/frictions/note.py:57`; change the
`migrating-trackers` skill for the new `codescout trackers` mapping; update the hook tests and the 4
reconnaissance-eval scenarios that hold old paths.

## Left to the builder

- Whether old-catalog hex ids still resolve after a move (`artifact_id_from_abs` derives them from
  the absolute path; `doc_ref.rs` keeps old rows for E4a-R18). Measure on a copy before the real
  migration; if they break, the migration rewrites them as it rewrites paths.
- How `migrate` reuses the plan / apply / check shape of `src/librarian/tracker_migration/`.
- The exact wording of refusals and notes, in the style of `new.rs`.
- The order of work against `feat/box-templates-lenient-20261124` (another session's branch, which
  also edits `templates.rs` and `new.rs` and rebases after `feat/box-dir-20261124`).
