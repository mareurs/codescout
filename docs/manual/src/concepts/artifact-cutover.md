# Artifact Cutover: `codescout cutover`

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

```text
codescout cutover plan    # dry run: print what would move, write nothing
codescout cutover export  # write the plan into the working tree
codescout cutover build   # build the new catalog from HEAD
```

The old catalog (`catalog.db`) holds facts that no committed file holds: events,
observations, manual links, augmentation shapes, and params. The new catalog
(`.codescout/derived.db`) reads committed text only. `codescout cutover` moves each of these
facts into a committed file. When it cannot move a fact, it names the fact in a
report. Then it builds the new catalog.

## The three subcommands, in order

1. **`cutover plan`** reads the old catalog and the committed files of `HEAD`. It
   prints the report. It writes nothing: not to the old catalog, not to the
   repository, not to a report file.
2. **`cutover export`** does the same, then writes the plan into the working tree.
   It makes one atomic write per file. It keeps the report beside the old catalog.
   You commit the changed files yourself.
3. **`cutover build`** builds `.codescout/derived.db` in this checkout from `HEAD`.
   It builds only when a plan of `HEAD` writes nothing. Run it after the commit.
   Git must ignore the file (see Build).

The usual sequence is:

```bash
codescout cutover plan                # read the report
codescout cutover export              # write the files, read the report again
git status --short                    # the files the report lists, no .codescout/write.lock*
git add <the files>; git commit       # you commit; the tool never does
codescout cutover plan                # the plan writes nothing
codescout cutover build               # .codescout/derived.db appears in this checkout
```

All three take the same options:

| Option | Meaning |
|---|---|
| `--old-db <file>` | The old catalog. Default: `LIBRARIAN_DB`, else `catalog.db` in the `librarian` directory of the local data directory. |
| `--old-root <path>` | Another spelling of the repository root that old rows carry. Absolute. Repeat it for each spelling. |
| `--project <path>` | The project directory. Default: the working directory. The git root at or above it is used. |
| `--json` | Print one JSON object instead of markdown. |

The plan is a function of `HEAD` and the old catalog. It does not read the working
tree. Uncommitted edits are invisible to it, so commit or stash first.

## Before the first run: extend the key space

Some subtrees hold files whose names another tool dictates: `AGENTS.md` and `SKILL.md`
for agents, `.github` templates, a book source, recorded evidence. The cutover renames
a file when its name gives no valid key, such as `My_Notes.md`. It must not rename a
file that another tool reads by name.

The report refuses such a rename (see below). Other names
cause trouble without a rename: `AGENTS.md` gives the valid key `agents`, and several
folders that hold one make the key collide.

In these cases the report tells you to extend `.codescout/key-space.toml`. Do it
before the run. List the subtree under `exclude`, commit the file, and run `cutover
plan` again. The plan reads `HEAD`, so an uncommitted change to the key space has no
effect.

```toml
exclude = [
    "contrib",
    "tests/fixtures",
]
```

A document in an excluded subtree has no key. The cutover leaves it alone.

## The migration window

The tool needs the old catalog to stay unchanged while it runs. Stop every codescout
process first: every MCP server, every hook, every other CLI run.

The tool refuses when a `-wal` or `-shm` file lies beside the old catalog. It also
refuses when a `-journal` file that is not empty lies there. One of these files
means another process holds the catalog open, or one stopped without closing it.
Run this command, then run the cutover again:

```bash
sqlite3 <old catalog file> 'PRAGMA wal_checkpoint(TRUNCATE)'
```

The tool checks four times:

1. when it opens the old catalog, for side files;
2. after it reads the rows, for side files;
3. after it reads the rows, for a change in the size or the modification time of the
   file;
4. for `export`, once more before the first write, for both.

A change that check 2, 3 or 4 finds gives the refusal `the old catalog changed while
it was read`. Stop the process that wrote and run the command again.

`export` also refuses in these cases:

- `.codescout` in this checkout is a link, is not a directory, or resolves to another
  directory. `export` deletes nothing in that case.
- A link, a directory, or (on Unix) a file with more than one hard link at
  `.codescout/derived.db` or a side file, or a file that git tracks there. `export`
  deletes nothing in that case. `build` refuses the same names with the same texts, such
  as `<name> is a link, and a write does not go through a link`.
- The project write lock is not free. Another codescout process writes to the
  project. The lock file is `.codescout/write.lock`, in the nearest directory (from
  the project up to the git root) that holds `.codescout/project.toml`. `export`
  creates this file and `.codescout/write.lock.holder` when they are not there. Both
  hold runtime state. Keep both out of git: add `.codescout/write.lock*` to
  `.gitignore`, and check `git status --short` before you commit.
- The lock file cannot be opened. A link or a directory at that path does this.

`export` tries the lock for 250 milliseconds. When the lock is not free in that time,
`export` refuses. It exits with code 2 and writes nothing.

When every check passes and the lock is taken, `export` inspects those names once more
and deletes an existing `.codescout/derived.db` and its `-wal`, `-shm` and `-journal`
files: the file is a cache that `build` makes again. The first line of the report says
so. When only side files were there, one line names each of them. The JSON report always
has a `deleted` key: the list of the relative paths removed, `[]` when none. A deletion
that fails after others succeeded refuses with a reason that names the paths already
deleted. Stop every codescout process on the checkout first: a server that holds the
file open writes into the deleted file until it restarts.

## What the tool never does

- It never commits, stages, or moves anything in git. You commit.
- It never writes a row into the old catalog. It opens the file read-only.
- It never renames a file that code reads by path, and it never rewrites the citation forms of a frozen file (see below).
- It never changes a file that you changed since `HEAD`. `export` refuses that file
  with `changed since HEAD: commit or revert it, then run again`. It still writes
  the other files.
- It never replaces a file with a rename. A rename onto an existing name is refused
  (`target exists`).
- It never overwrites a report file.
- It never prints an absolute path. Paths in every text are relative to the
  repository. The old catalog is called "the old catalog".

## Reading the report

The report has one line per class of old fact. Each class ends in one of four
statuses. The markdown report prints `already exported`. The JSON report spells it
`already_exported`.

| Status | Meaning |
|---|---|
| `moved` | A committed file changes for this fact. `export` writes the change. |
| `already exported` | The committed text already holds the fact. Nothing to do. |
| `skipped` | The fact stays in the old catalog on purpose. The reason says why. |
| `unrecoverable` | The tool cannot move the fact. The reason says why. You decide. |

The classes are:

| Class | Fact |
|---|---|
| `params_entry` | An entry of an augmentation's entry collection. `moved` writes a section for an entry that the text does not define. It also writes a `params-entry` block with the fields that a defined entry's section lacks. |
| `params_other` | A params key outside the entry collection. It has no committed home. |
| `augmentation_shape` | The prompt and the shape of an augmentation. They go to a sidecar file. |
| `event` | An event. It goes into the `## Events` section of any document but a ledger or a collection index. A ledger declares `entry_prefix` or an augmentation (`expects_augmentation`), or is a `kind: tracker` document with two or more `## F-3 — title` entry headings. |
| `observation` | An observation. It goes the same way as an event. |
| `manual_link` | A link made by hand. It becomes a relation line under `## Relations`. |
| `write_cite` | A citation that a tool call wrote. It becomes a `**Cites:** [[key]]` line as the last line of the citing entry's own text. |
| `rename` | A file whose name gives no valid key. |
| `citation` | An old citation form in prose. `moved` rewrites it into the grammar. |

A `params_entry` item has one of these reasons:

- `section recovered from params` (`moved`): the text does not define the entry.
  The tool writes a section. The section holds the entry's fields in a
  `params-entry` block.
- `missing fields written to the entry's params-entry block` (`moved`): the text
  defines the entry, and its section lacks some fields. The tool writes one
  `params-entry` block with those fields. The block goes before the first heading
  that follows the entry's heading. If no heading follows, it goes at the end of
  the section. Lines already there keep their bytes.
- `entry is defined in the text` (`already exported`): the section holds every
  field of the entry.
- `entry exists; fields not in text: …` (`skipped`): the section already holds a
  `params-entry` block. The tool does not edit it. The reason lists the fields
  that the section lacks.
- `the fields block would not read back as the entry's` (`unrecoverable`): the
  place for the block lies inside a code fence. Or the text with the block does
  not show the fields in the entry's section. The tool writes nothing.
- `the section would not read back (an unclosed code fence before it?)`
  (`unrecoverable`): an unclosed code fence swallows the new section. The tool
  writes nothing.
- `section cannot be rendered: …` (`unrecoverable`): the tool cannot render the
  section. The reason ends with the cause.
- `entry id is not a token` (`unrecoverable`): the entry has no `id`, or its `id`
  is not a token. A token is one to three capital letters, `-`, and digits, such
  as `F-12`.
- `params entry is not an object` (`unrecoverable`): an element of the entry
  collection is not a JSON object.
- `the entry collection is not an array` (`unrecoverable`): the entry collection
  is not a JSON array. The tool reports one item for it.
- `frontmatter does not parse; the high-water mark cannot be kept`
  (`unrecoverable`): the document has a frontmatter block that does not parse.
  The tool reports each entry and writes nothing.
- `document not in HEAD` (`unrecoverable`): `HEAD` does not hold the document. The
  tool reports each entry of it.
- `document is outside the key space or has no text` (`unrecoverable`): the key
  space excludes the document, or it has no text. The tool reports each entry of
  it.

A field counts as held in these cases:

- The section's `params-entry` block has the key with an equal value.
- A prose line of the section holds the key and the value. Heading lines, the
  `**Valid:**` line, and the block are not prose lines.
- The title part of the entry's heading (the text after `<TOKEN> — `) equals
  `title`.
- The value says nothing: `null`, an empty text, an empty list, or an empty
  object.

On a prose line, the key may have any case, and a text value must stand as a whole
word. So `reopened` does not hold `open`, and `highest` does not hold `high`. A
value that is not text always has to stand as a whole word. The key and the value
still only have to occur in the same line. The tool writes only the fields that
no line holds.

The values in a `params-entry` block are inert. The derived catalog and
`trackers apply` never read them, and `status` is no exception. The tool does not
rewrite old citation forms inside a block.

`## Rewrites` does not list block inserts. `## Files` shows each file that has
one.

The fields of an entry go into a file that code reads by path, and into a file under
a dot directory or in an mdBook, like any other document. A params entry stays
`unrecoverable` for the reasons above: a document that `HEAD` does not hold or that lies
outside the key space, a document whose frontmatter does not parse, an `id` that is not
a token, an element that is not an object, a collection that is not an array, and a
section or fields block that would not read back.

A `skipped` event has one of these reasons:

- `no committed home yet: kind has no text twin`
- `git history of the file holds it`
- `the frontmatter holds it`
- `the worktree overlay is removed`

An event, an observation or a manual link is `unrecoverable` with one of these reasons when
its document cannot hold a section or a relation line. Only the source of a link is judged, so
a link to a ledger is still written. A ledger declares `entry_prefix` or an augmentation
(`expects_augmentation`, as a flat tracker does), or is a `kind: tracker` document with two
or more `## F-3 — title` entry headings, and a collection index has
`kind: collection`. A box entry, a bug file and a spec are homes. The cutover edits a
file that code or a harness reads like any other home: the live `event_create` is the
writer that leaves such a file alone.

- `no committed home: not a single-writer document: a ledger`
- `no committed home: not a single-writer document: a collection index`
- `no committed home: not a single-writer document: frontmatter does not parse`

A `skipped` observation has this reason:

- `carried by its note event`: the note event holds the same text, so its section
  holds the fact.

An observation is `unrecoverable` with `another section holds id observation-<n>`
when the text holds a section with its id and other content. Another machine wrote
that section for its own observation.

A skipped or unrecoverable row stays in the old catalog. The section `## Rows with no committed home`
lists these rows by file.

A `write_cite` item has one of these reasons:

- `cites line written` (`moved`): the tool wrote `**Cites:** [[key]]` as the last line
  of the citing entry's own text. The line goes before the first nested entry or event
  section of that entry.
- `the entry already holds the line` (`already exported`): the entry's own text holds the
  identical line. A line in a nested entry does not count.
- `the destination has no name in the key space` (`unrecoverable`): the cited document
  has no grammar form.
- `the entry's section is not found in the text` (`unrecoverable`): no heading defines the
  token of the citing entry.
- `the entry token is defined by more than one section` (`unrecoverable`).
- `the line would not read back as a citation of the entry (an unclosed code fence before
  it?)` (`unrecoverable`): the tool writes nothing.
- `document not in HEAD` and `document is outside the key space or has no text`
  (`unrecoverable`): the citing document cannot be edited.

Read these sections before you run `export`:

- `## Not moved` lists every `skipped` and `unrecoverable` item.
- `## Frozen files and blocked renames` lists each rename that the tool did not make.
- `## Rewrites` lists every prose change as `path:line`, the old text, and the new
  text. Read this section. It is your last look at the prose changes before they
  are written. It does not list the sections and blocks that `params_entry` items
  add. `## Files` names the files that hold them.
- `## Files` lists every file in the plan.

After the report, `export` adds `## Export result`. It counts the files `written`,
`renamed`, `unchanged`, and `refused`, and it lists each file that was written,
renamed, or refused. The last line names the next step: `Commit the changed files,
then run: codescout cutover build`. A second `export` finds every file `unchanged`.

`export` keeps the report beside the old catalog, as
`cutover-report-<name>-<commit12>.md` and `.json`. A later run never overwrites
them. It uses `-2`, then `-3`, and so on.

## Renames

A rename gives a file the name its key needs. The new name is the old name in ASCII
lowercase. Each run of other characters becomes one `-`. `My_Notes.md` becomes
`my-notes.md`. The file stays in its folder. The tool then rewrites every citation
of the old name, so no `[[My_Notes]]` is left.

The tool refuses a rename and reports it with one of these reasons:

| Reason | Meaning |
|---|---|
| `folder index: rename the folder by hand` | The folder name is the problem, not the file. |
| `no canonical name` | No valid name remains after the rule. |
| `hex-shaped name` | The new name is 16 hex digits. It would read as an artifact id. |
| `target exists` | The new name is already a file, or the old catalog holds a live row for it. |
| `key collision` | Another document holds the new key. The report suggests `<parent folder>-<stem>`. |
| `named by code` | A code file holds the old name or the old path (see [Frozen files](#frozen-files)). The detail lists `path:line`. |
| `frozen: <why>` | A tool reads the file by path. See below. |

## Frozen files

Another tool may read a markdown file by path. Two rules follow.

- A file that code names is not renamed. The `export` step still edits its text: it
  rewrites old citation forms, and it adds entries, events, links and sidecar
  declarations. `## Edited files that code reads` in the report lists each such file
  with the reason (`--json`: `edited_code_read`). An edited `include_str!` file
  changes the binary, so commit it as such. The section also lists each edited file
  that a program reads by name or content, whether or not code names it: a file under
  a dot directory, a page of an mdBook, and a root `CLAUDE.md` or `AGENTS.md`.
- A file under a directory whose name starts with `.`, and a page of an mdBook, keep
  their old citation forms. Each rewrite that the tool would make there becomes an
  `unrecoverable` item with the reason `frozen: <why>`. Entries, events, links and
  sidecar declarations still go into these files.

A rename is blocked in these cases:

- Code names its path. The reason reads `code names its path at <path>:<line>`.
- Code in the same folder names the file. The reason reads `code in its folder names
  the file at <path>:<line>`. A Rust `include_str!("./prompt.md")` does this.
- It lies under a directory whose name starts with `.`. The reason reads `it lies
  under the directory <name>, whose files other tools read by name`.
- It is a page of an mdBook. The reason reads `mdBook reads it: <book.toml> names
  its folder as the book source`.

To read a `frozen:` reason, open the `path:line` it names. That line holds the name
of the markdown file.

**What counts as code.** The code scan reads the text files of `HEAD` that are not
markdown. It skips these files, because they name documents as data:

- data and log files: `.jsonl`, `.json`, `.txt`, `.csv` and `.log`;
- the audit trail under `.codescout/audit/`;
- every subtree that the key space excludes.

Every other text file counts as code: source files, scripts and configuration, such
as `.rs`, `.py`, `.sh`, `.toml` and `.yaml`. A comment counts too. A doc comment that
holds `docs/issues/x.md` blocks the rename of that file. A repository whose code cites
documents in comments can report many blocked renames.

For each blocked rename, decide:

1. Open the line that the reason names.
2. If code reads the file at that line, leave the file as it is. The tool is right.
3. If the line only mentions the file, nothing reads the file by path. A comment is
   an example. Change the file by hand, commit, and run `cutover plan` again. The
   plan reads the new `HEAD`.

A data tree with another extension can block renames too. Exclude that tree in
`.codescout/key-space.toml`, commit, and run `cutover plan` again. The markdown
files of an excluded tree have no key.

## Build

`cutover build` plans `HEAD` and refuses while the plan would still change a file:

```text
the export is not committed: <n> files would change. Run codescout cutover export, commit, then run this again
```

When the plan writes nothing, `build` creates `.codescout/derived.db` in the git root
of this checkout. It builds from the committed files of `HEAD`, not from the working
tree. It prints the number of documents, entries, edges, chunks, skipped files, and
problems it stored.

Each checkout has one `derived.db`: its own. A linked worktree and a clone each keep
their own file, and a build in one checkout does not change the file of another. Run
`build` in each checkout that needs one.

codescout brings a checkout's `derived.db` up to date with `HEAD` and the working tree
when it reads it: a refresh. A new linked worktree copies the main checkout's
`derived.db` before its first refresh, so that refresh reads only what differs between
the two checkouts. When the copy cannot be taken, for any reason, the worktree builds
its own file as a clone does. A refresh whose change touches a path name that is not
UTF-8, or that holds `\` or U+FFFD, rebuilds the whole file. That costs about as much
as a build from nothing: a few seconds for a repository the size of codescout's own.
While such a file is uncommitted, every refresh rebuilds the whole file.

A second `build` rebuilds the same file in place. A `-wal`, `-shm` or `-journal` file
that a killed build left is not an error: SQLite recovers it. A `derived.db` that
holds no build is built over too.

`build` refuses with code 2 in these cases:

- `HEAD` moved after the plan.
- A `-wal`, `-shm` or non-empty `-journal` file lies beside the old catalog. Stop every
  codescout process, then use the `sqlite3` command above.
- Git does not ignore `.codescout/derived.db` and its `-wal`, `-shm` and `-journal`
  files. `build` writes them in the working tree, and the next `git add -A` can then
  stage them. Add this line to `.gitignore`, or to the `info/exclude` file of the
  repository (`git rev-parse --git-path info/exclude` prints its path), then run
  `build` again:

  ```text
  /.codescout/derived.db*
  ```

  A rule from any source that git reads, such as `core.excludesFile`, also counts.
- `.codescout` in this checkout is a link, is not a directory, or resolves to another
  directory. `build` writes only inside the checkout. Replace it with a directory.
- `.codescout/derived.db` or one of its side files is a link. On Unix, a file with more
  than one hard link is refused too. A write through it would also change the file
  under its other name. Remove it.
- Git tracks `.codescout/derived.db` or one of its side files. `build` would
  overwrite a committed file. Run `git rm --cached <file>`, commit, then run `build`
  again.
- `.codescout/derived.db` is not a new catalog. It is a file of another program.
- A newer codescout made `.codescout/derived.db`.
- `.codescout/derived.db` cannot be created or opened. Check that the `.codescout`
  directory of this checkout is writable.
- The tool cannot inspect `.codescout` or one of the files, cannot read the git
  index, or cannot tell whether git ignores the file. The refusal says which.

The old catalog is never written.

A `derived.db` beside the old catalog is unused. Delete it.

The vector cache is `vector-cache.db` in the librarian directory of the machine: the
directory of `LIBRARIAN_DB` when it is set, else the `librarian` directory of the
local data directory. Every checkout shares it. An old codescout binary never opens
`.codescout/derived.db`.

## Reading through the derived index

The MCP server reads a checkout's documents from `.codescout/derived.db` once the root
`.gitignore` committed at `HEAD` holds the line `/.codescout/derived.db*`. The committed
line is the switch. The same line in `info/exclude` or in a global excludes file lets
`build` run, but it does not switch the reads. A repository without the committed line
reads the old catalog, as before.

| Call | What it reads from the derived index |
|---|---|
| `doc(get)` | The document, its latest event and its freshness; with `links`, the citations its file writes and the citations of it. |
| `doc(event_list)` | The event sections of the file. |
| `doc(graph)` | The resolved citations; with `include_events`, the event sections of each document it visits. |
| `doc(state_at)` | The file in the tree of the cutoff commit. |
| `librarian(workspace_state_at)` | The tree of the cutoff commit, at scope `project`, `repo`, `umbrella` or `all`. |
| `doc(find)` | A structured find at scope `project`, `repo`, `umbrella` or `all`. |
| `librarian(doctor)` | The documents of each checkout of the scope and the key problems of the index; the catalog-row checks still read the old catalog. |
| `librarian(link_scan)` | The citation edges of the index, plus the legacy citation forms of the files. |
| `librarian(audit_doc_refs)` | The key of a document that a 16-hex id names, for the remedy. |

These read the old catalog: `doc(find)` with `semantic`, `librarian(status)` and
`librarian(context)`. The CLI (`codescout doc …` and `codescout call doc`) reads the
derived index in a repository that has opted in, and the old catalog elsewhere: see
[The CLI and `rel_path`](#the-cli-and-rel_path).

The per-document readers (`get`, `event_list`, `graph`, `state_at`) resolve their `id` in
the session's own checkout only. A key names a document of this checkout; a
`[[repo/key]]` of another repository is refused. A 16-hex id whose old-catalog row lies
outside this checkout (another umbrella member, another worktree) is answered from the
old catalog, with the events the old catalog replays; an id the old catalog does not
hold and no document of this checkout has is refused as not in this checkout's
derived index. So a derived `find` at scope `umbrella` and a `get` of one of its items
from another member can read two different stores.

### The order of the cutover steps

Commit the files that `cutover export` wrote **before** you commit the `.gitignore` line,
or in the same commit. The line alone switches every derived reader (`get`,
`event_list`, `graph`, `state_at`, `workspace_state_at` and `find`) to the derived index
of the files. A repository that carries the line but has not committed its exported
events shows no events on the derived path: the old catalog's events are not read there.

### Events

When a call reads a document of this checkout's derived index, its events are the event
sections of its file. A call whose subject the old catalog serves (a 16-hex id of a row
outside this checkout, or of a file of this checkout the index skips: outside the key
space, a symlink, not UTF-8) shows the old catalog's replayed events instead. On the
derived index these are not shown:

- events of the kinds `field_patch`, `status_change`, `superseded_by`, `worktree_fork`
  and `worktree_merge`. The cutover writes no section for them; the report lists them
  as skipped.
- an event that has no section in the file, such as one that `event_create` recorded
  with `text_twin: "skipped: …"` and that no committed export wrote.
- the events of a document that is no longer in the tree. A call that names it is
  refused.

`mutates_artifacts` in `event_list`, and the `mutates` edges of `graph`, mix two forms.
A form `[[key]]` (or `[[repo/key]]` with the name committed in this checkout's
`.codescout/repo.toml`) that names exactly one document of the index shows that
document's key. Any other form shows its own text: a key that no document has or
that several share, an entry `[[key:TOKEN]]`, another repository. `graph` adds no node
for any `mutates` target: the edge's `dst` is a node only when the walk visits that
document for another reason.

### `state_at`

`state_at` reads git, not events. It parses the file at the document's current path in
the tree of the cutoff commit. It does not follow a rename: a document with no file at
that path in that commit is refused. `commit` is a hash prefix of at least four
hexadecimal characters that names one commit reachable from `HEAD`. `timestamp` names
the newest first-parent commit of `HEAD` at or before it. `as_of` is the committer time
of that commit in milliseconds, and `as_of_commit` is its hash.

For an entry document, the status is the last item of its `log` dated on or before the
UTC date of the cutoff. The log is read from the file at `HEAD`, which keeps the history
that a squash merge erases from git. When `HEAD` holds no file at that path, the log is
read from the cutoff commit. `status_note` says that log dates are UTC days, or that no
item is that early (the status is then the frontmatter status at the cutoff commit).

`freshness_at_as_of` is `superseded` whenever the status at the cutoff is `superseded`.
Otherwise it comes from the history rows the index keeps. When none can be used, it is
`unknown`, and `freshness_note` is `history is bounded` or `no history row at or before
the cutoff`.

### `workspace_state_at`

`workspace_state_at` lists the documents of the tree at the cutoff commit, not today's:
a document deleted since is listed, a document added since is not. `kinds` reads each
document's metadata at the cutoff. `include_archived` reads the status the item reports
(`status_at_as_of`): for an entry, the status its log gives at the cutoff (as for
`state_at`), else the frontmatter status in that commit. The answer keeps the first 200
by repository, then `rel_path`; `more_in_scope` counts the rest. `freshness_now` comes
from the current index. A document that is gone now has `present_now: false` and
`freshness_now: "unknown"`.

At scope `umbrella` the cutoff is resolved in the session's own checkout first, so a
`commit` must be a hash of that checkout: a hash from another member's history is
refused with the same text as any other commit this checkout does not hold. Each other
member reads its newest first-parent commit at or before that commit's time (or the
`timestamp` given). `cutoffs` names the commit of each member that answered. A member
with no commit that early is in `hints.checkouts_failed`.

### Wider scopes

`scope="repo"` reads the index of the whole checkout. `scope="umbrella"`, and
`scope="all"` (an alias of it when the project has an umbrella), read the index of each
member checkout. The members are the entries of the `[[umbrella]]` block in the global
`workspace.toml`, not a scan of repository names. Members with one git root are one
checkout.

A wider scope reads the derived index only when every member has opted in. One member
that has not sends the whole call to the old catalog. The answer then has
`hints.scope_store = "old_catalog"`, and `hints.not_opted_in` names those members. A
member with no git repository is named by its directory, and `hints.not_opted_in_hint`
tells you to run `git init` in it and commit its files. A page never mixes the two
stores. `librarian(doctor)` is the exception: it serves each member from its own store
(see [Doctor](#doctor)).

`doc(find)` at scope `project` or `repo` adds
`widen_to_umbrella: {"members": N, "call": "scope=\"umbrella\""}` when the project has an
umbrella. `N` is the number of entries in the umbrella's `members`, whatever they hold.
The call spells `scope="umbrella"`; the `expand` hint of the old catalog spells
`scope="all"`. `more_in_umbrella`, `more_in_workspace` and `more_in_workspace_hint` are
not given on the derived path.

### Partial answers

The members open at the same time, each on its own thread, against one deadline: half
of the project's `tool_timeout_secs` (30 seconds at the default of 60). A member that is
still opening at the deadline is left out. The answer then has `partial: true` at the
top level, `hints.checkouts_pending` with the members' names, and `hints.partial_hint`.
A member whose open fails is in `hints.checkouts_failed`, a list of `{repo, message}`.
The counts cover the members that answered. The open of a pending member goes on: repeat
the call to include it.

A member with no `derived.db` yet builds it on its first open: 6 to 10 seconds alone for
a repository the size of codescout's own. In a measurement on one 64-thread machine, 16
to 17 such members opened at once answered within the 30 seconds. With 18 or more, at
most one answered: the builds share the processors and finish together.

### Doctor

`librarian(doctor)` on a checkout that reads its derived index checks the documents of
each checkout of the scope:

- `project`: the session's checkout and, in a linked worktree, the main checkout;
- `repo`: every checkout of the repository (each linked worktree whose directory exists);
- `umbrella`, and `all`: every member of the umbrella.

The members of the umbrella are read at every scope, for the count of citations from
outside a document. Each checkout is served from its own store, and
`summary.served` lists them as `{member, source}`. `source` is `derived` (its index
answered), `old_catalog` (it has not opted in, or it has no git repository), `pending`
(its index was not open at the fan-out deadline) or `failed` (its index could not be
read). A `pending` or `failed` checkout is checked from the old catalog. The main
checkout of a worktree session is named `<name> (main checkout)`.

The checks of catalog rows (path forms, worktree rows, frontmatter ids, augmentations)
read the old catalog as before. The checks of documents read the documents of each
`derived` checkout. A row about such a document has `path` relative to its checkout,
`key`, and `checkout` when the document is not in the session's checkout.
`artifact_id` is given only where the key does not name the document alone, for example
no key, a key that several documents share, or a document of another repository. A file outside
the key space is not a document of the index, so these checks do not read it.

Two checks exist only here. `duplicate_key` gives one row for each document that holds a
shared key, so `summary.by_check.duplicate_key` counts the holders, not the keys.
`invalid_key` gives one row for each file whose name gives no key. Each runs once for
each `derived` checkout of the scope. Each is a key of `summary.by_check` when it ran on
at least one checkout. A `pending` or `failed` checkout of the scope, which they did not run
on, is listed in `summary.not_run` as `{check, reason, scope}`, where `scope` is the
checkout's name. A checkout served from the old catalog is not listed there: `summary.served`
names it as `old_catalog`, and the key checks did not run on it either. `summary.not_run` is
`[]` when no checkout of the scope was `pending` or `failed`. When the session's own index
cannot be read (it does not open, git cannot read the repository, or the build is not done
by the deadline), the report is still given: the document checks read the old catalog, and
both key checks are in `summary.not_run`.

`summary.served` and `summary.not_run` are given only on a run that tried the derived
index. A repository that has not opted in gets the report it got before, and
`summary.by_check` has neither key check.

`catalog_health.cross_root_cites_edges` counts the `[[repo/key]]` citations from a
document inside the scope whose `repo` is a checkout the report reads and whose key
exactly one document of that checkout holds, outside the scope.

### Link scan

`librarian(link_scan, write=true)` is refused: the index derives every citation edge
from the files each time it is read, so there is no row to write. To change an edge,
edit the citing file. A `scope` other than `project` is refused, and `limit` is not
used.

The report reads the edges of the index:

- `dangling`: `unknown_key` and `undefined_token` edges, and 16-hex ids that a
  non-empty old catalog does not hold (`counts.dangling_dead_ids` gives their share);
- `ambiguous`: `ambiguous_token` and `key_collision` edges;
- `cross_repo`: `[[repo/key]]` citations;
- `malformed`: citations the grammar refuses.

Each finding names its citing document by `key` and `rel_path`. `legacy_forms` counts
the citation forms the grammar does not take: `hex_id` (a 16-hex id the old catalog
holds; `cite_as` gives its `[[key]]` where one document holds that key), `dead_id`,
`path_link` (a Markdown link to a document of the index), `stem_token`
(`<stem>:TOKEN`) and `double_qualified` (`<a>:<b>:TOKEN`). An empty or unreadable old
catalog calls no id dead.

The old report's fields for writing are not given: `edges_missing`, `edges_stale`,
`edges_added`, `edges_pruned` and `prefix_conflicts`. Do not compare `counts.dangling`
across a run before and a run after the repository opted in: the two count different
things. Both count a dead 16-hex id; the old scanner also counts a bare token whose prefix
is known but that no document defines, and with an empty catalog every 16-hex id, while
here a bare token is never dangling and an empty catalog calls no id dead.

### Hex ids in `audit_doc_refs`

On a repository that has opted in, a 16-hex id is the old identity of a document. When
the old catalog holds it, or the old catalog is empty or cannot be read, the finding is
`legacy_id` at `Low`: `--fail-on` does not count it, and the tracker opens no issue for
it. Its `notes` give the `[[key]]` to cite where the document has a key. An id that a
non-empty old catalog does not hold stays `artifact_missing` at `High`. A document that
quotes its own id is not a finding.

### Links in `doc(get)`

`links` and `entry_links` come from the edges of the index. An item is
`{key, rel_path, rel, kind, line}` (`entry_links` adds `token`), with `id` only where
the key does not name the document alone. Links that only the old catalog holds are not
shown until the cutover writes them into the files: for example links made with
`doc(link)`, entry citations written by `append_entry`, and citations by a 16-hex id, a
Markdown path link or `<stem>:TOKEN`. `links_note` in the answer says so.

## Writing through the derived index

In a repository that has opted in, `doc(update)`, `doc(delete)` and the box writes that go
through `doc` resolve their key over the derived index, as the reads do, and edit files in the
session's own checkout. From a linked worktree that is the worktree's file: nothing forks, so
no shadow row, `worktree_fork` event or `worktree_of` link appears. A key the index does not
hold is refused with a message that names the key and no absolute path. So is a 16-hex id that
only the old catalog holds: the refusal is led by the field (`id`) and says to name the
document by its key, which `doc(find)` lists. `doc(augment)` resolves its `id` the same way and
stores the augmentation in the main checkout's row; a linked worktree refuses it. A repository
that has not opted in is refused by `create`, `update`, `move`, `delete`, `augment`,
`append_entry`, `event_create`, `link` and `rekey_prefix`, and by the anchor write of `add --anchor`, `supersede` and
`reaffirm`. The box writes `add`, `supersede`, `reaffirm`, `new` and `promote --to <box>` call
them and are refused with it; `now`, `edit`, `close` and `promote --to-file` call `update` and
are refused by it, or, for an entry the old catalog does not hold, by the read of the entry (no
catalogued document); `end` calls none of them. Nothing is left changed: the refusal of one of
those `doc` writes says to commit the line `/.codescout/derived.db*` in `.gitignore` and repeat
the call. `move` renames the document's file and rewrites the citations of its key, and
`rekey_prefix` rewrites the ledger and its declared sidecar: neither reads or writes an
old-catalog row.
(`codescout box new` copies the scripts of its template first and removes the copy when the
door refuses.) `delete` of a document whose file is gone drops its old-catalog row at that
path, and is refused when there is none.

`doc(create)` writes the new file in the session's own checkout: from a linked worktree that is
the worktree's folder, and the main checkout's files and rows are not touched. It answers
`{key, rel_path}`, with `id` only where the key cannot name the file, and no `abs_path`. A `repo`
names the session's own root and nothing else: any other root is refused, and the refusal says to
repeat the call with `workspace=<that repository>`, whatever the state of the opt-in. The same
holds for the entry, collection and box creates.

`doc(append_entry)` resolves its `id` over the derived index the same way and allocates the entry
id from the ledger's file. A repository that has not opted in is refused with the same line to
commit. A 16-hex cite that the index does not hold, such as a document that only the old catalog
holds, is refused separately: the refusal is led by `cites`, names the id, and says to cite the
document of this checkout by its repo-relative path.

`doc(event_create)` and `doc(link)` resolve every document they name over the derived index in one
read: the `id`, each `also_mutates` item and a `superseded_by` target of an event, and the `src_id`
and `dst_id` of a link. They write the session's own checkout: from a linked worktree that is the
worktree's file, and a document that the main checkout holds and the worktree has no file for is
not one of its index, so it is refused, by its key or by the main checkout's id, and nothing
forks. A repository that has not opted in is refused with the same line to commit. An id that only
the old catalog holds is refused, in any of those fields, led by the field. The document is judged
on the file the text goes into: a worktree copy that is a ledger refuses a note although the main
checkout's file is a plain document.

The only write to the old catalog is the existing row whose path is the file's: `update`
refreshes its status, title, owners, tags, hash and times, and `delete` removes it with its
events, links and vectors. Neither creates a row, and in a worktree neither touches the main
checkout's row. A body write records no `field_patch` event. Every `doc` write on an opted-in
checkout holds the checkout write lock, `.codescout/checkout.lock`, for the whole call.

Typed events, links, `params` and citations keep old-catalog rows, made on demand;
`append_entry` allocates its id from the file. A write of an event, a link or a citation in a
linked worktree forks the main checkout's row of each document it names that has one (a
citation names its ledger), and makes a row at the worktree path for one that has none.
`merge_worktree` folds a fork's events, links and observations onto the main row, then deletes
the fork: the `entry_cite` rows of a citation are deleted with it and are not folded. A
worktree refuses `params` (any action), `commit_refresh` and an entry-prefix claim; in the main
checkout `update` applies them only to an existing row.

Once every checkout of a repository's umbrellas has opted in, its rows are not kept: `reindex`
skips its old phase (`old_phase_skipped`), `create` writes no row unless `augment` is set, and
`doctor` lists the row checks it did not run under `summary.not_run`.

A box write that goes through `doc` runs from a linked worktree of an opted-in checkout too, in
the worktree's own folder, whatever the box's `commit` mode. An unbatched `commit: new-entries`
add made in a worktree commits on the worktree's branch. A `commit: batched` box records in
that worktree's own state folder, and `codescout box flush` there commits on the worktree's
branch. `codescout box <box> end` and a script verb run from a linked worktree whether or not
the checkout has opted in: neither asks for the opt-in. An `add` or an `edit` with
`--attach --hidden`, and a `promote` of an entry with local files, are refused in a linked
worktree.

## The CLI and `rel_path`

`codescout doc <verb>` and `codescout call doc` both send the verb through the dispatcher
of the MCP `doc` tool. A key (`conventions` or `[[conventions]]`) works in the id argument
of every verb: `get`, `update`, `move`, `link`, `augment`, `event create` and
`event list` included. A key that two files hold, or that no file holds, is refused as
it is on MCP. The dispatcher stamps the audit verb (`doc.<action>`) after it resolves the keys
it resolves itself, so a key it refuses leaves no stamp: `move`, `rekey_prefix` and `gather`
always, and `get`, `event list`, `graph` and `state_at` in a checkout that does not read its
derived index. The writers (`update`, `delete`, `augment`, `append_entry`, `event create`,
`link`) and the reads of a derived-index checkout resolve their keys in the verb, after the
stamp: a key they refuse leaves it.

### Where `key` and `rel_path` appear

| Output | `key` | `rel_path` |
|---|---|---|
| `doc(get)`, read from the derived index | string, or `null` when the file name gives none | path of the document |
| each item of `doc(find)`, read from the derived index | string, or `null` | path of the item |
| each item of `librarian(workspace_state_at)`, read from the derived index | string, or `null` | path of the document in the tree of the cutoff commit |
| `doc(create)` result, in every repository | string, or `null` when the name gives none | path of the new file |

`rel_path` is relative to the git root, with `/` separators. At scope `umbrella` and
`all` it is relative to the git root of the item's own `repo`. In a write result
(`create`, `link`, `augment`, `append_entry`) it is relative to the first
managed root that contains the file: the session's git root, then its project root, then
the workspace roots. In an ordinary session that is the git root. It is left out when no
managed root holds the file. Where no index is derived, a `create` result is
`{id, abs_path, rel_path, key}`; when no managed root holds the new file, `rel_path` is left
out and `key` is `null`. A create of an entry in a collection adds `collection`.
A read of the old catalog gains no field. On the derived path, [Keys in output](#keys-in-output)
says which outputs drop `id` and `abs_path`.

`doc(link)`, `doc(augment)` and `doc(append_entry)` name the file they wrote by `key` and
`rel_path` (see Keys in output), and are refused where no index is derived, so they have no other
answer; `update_entry` always refuses. A plain `link` whose line was written answers
`{"status": "ok", "key": …, "rel_path": …}`, and `codescout doc link --json` prints that object.
A `link` names its source's file; a `supersedes` link names the destination's file, whose `status`
it changes, and answers its own object (`ok`, `superseded`, `text_twin`) with `key` and `rel_path`
added. A `link` whose text twin was skipped answers
`{"ok": true, "text_twin": …, "key": …, "rel_path": …}`. `id` is added by the rule of Keys in
output. The human mode of the CLI prints `ok`.

### What the CLI reads

In a repository that has opted in, the CLI reads the derived index of the checkout, as
the server does. A read may write `<git root>/.codescout/derived.db`. In a directory
with no git repository, and in a repository without the committed ignore line, a CLI
read answers from the old catalog as before and creates no `derived.db`. A write answers by
`key` in a repository that has opted in and by `abs_path` elsewhere (see Keys in output).

Three things differ from a server call:

- **The project.** The CLI's current project is the canonicalised working directory of
  the process, or `--project`. Run from a subdirectory of a checkout, `find` is scoped
  to that subdirectory, while `rel_path` stays relative to the git root and the index
  is the repository's. `--project` naming another repository reads that repository.
  From a linked worktree the CLI gives the ids and paths the server gives.
- **Umbrellas.** The CLI takes umbrellas from the global registry only. The server also
  reads the project's own `.codescout/workspace.toml`, but only to name the project's
  umbrella: the members of an umbrella are looked up in the global registry on the server
  too. A project that declares its umbrella only in its own file has no umbrella in the
  CLI, and `scope="umbrella"` is refused ("scope=umbrella but no umbrella declared"). On
  the server it has an umbrella name that nothing can serve, and the same scope is refused
  ("umbrella `<name>` not found"). Both doors refuse; the record is
  `docs/issues/2026-11-20-scope-umbrella-cannot-find-an-umbrella-the-project-declares-only-in-its-own-workspace-toml.md`.
- **The timeout.** The CLI does not read the project's `tool_timeout_secs`; it uses the
  default, 60 seconds. At scope `umbrella` or `all` the member opens share a deadline of
  half of it: 30 seconds (see Partial answers).

### Cost of the first read

This section describes the cold build of a checkout's own index. A checkout with no
`.codescout/derived.db` builds it on the first read. A read that builds or refreshes
the index logs one INFO line, `derived index refreshed`, on stderr. The first read in a
linked worktree that has no index of its own is seeded from the main checkout's index. It
logs `derived index current after seeding` when the seed is current, `derived index not
seeded` when no seed could be taken, and the refresh line when a refresh follows the
seed. Standard output stays JSON in `--json` mode, and a read of a current index logs no
refresh line.

Measured on 2026-11-19 in a release build, on a clone of this repository (about
10,500 commits, 6,800 tracked files): the first read took 5.5 to 5.6 seconds, a read of
a current index 0.07 to 0.08 seconds, and a read after one uncommitted edit 0.13 to 0.14
seconds (medians of `get` and `find`). Earlier
measurements of a first build gave 5 to 18 seconds (the 6 to 10 seconds above is one of
them). The 5.5 seconds and the 5 to 18 seconds do not agree, and neither is a bound. A
process that a hook runs on a fresh checkout can pay the first build; whether that
hook's timeout covers it is not checked here.

Several processes that start together on a checkout with no `derived.db` each build
the whole index and then wait for one write lock. SQLite does not queue the waiters: it
polls for the lock, so a process can be passed over again and again. One that waits longer
than 5 seconds exits 1 with `database is locked` and prints no answer. Measured on this
repository, in a release build: 25 runs of 2 or 3 processes had no failure; 3 of 15 runs
of 5 processes had one failed process each (3 of 75 processes); 2 of 2 runs of 8 processes
had 3 failed processes each (the runs of 8 used a copy of the binary with statement names
added to its errors, not the release binary itself). In a dev build, which is the build the tests use: 3 runs of 3
processes had no failure, and 3 of 3 runs of 5 processes had 2 failed processes each. A
repeat call succeeds, because the index exists by then; run one read first when you
start many. The remedy is not decided. The record is
`docs/issues/2026-11-19-concurrent-cold-doc-reads-on-one-checkout-fail-with-database-is-locked.md`,
and the probe is `docs/boxes/quality/probes/files/2026-11-26-how-long-does-one-codescout-doc-process-take-when-the-cli/probe-cli-derived-timing.py`.

## Keys in output

In this section, "derived" means a repository that has opted in: its root `.gitignore`
at `HEAD` holds `/.codescout/derived.db*` (see
[Reading through the derived index](#reading-through-the-derived-index)).

On the derived path an output object that names a document carries `key` (a string, or
`null` when the file name gives none) and `rel_path`, and no `abs_path`. It carries the
16-hex `id` too exactly when the key cannot address the document:

- the key is `null`;
- another document of the same checkout holds the key;
- the document belongs to another repository than the session's (an item at scope
  `umbrella` or `all`, or a `create` into a root outside the session's git root);
- the check could not run, or could not tell that the key addresses the document. For a
  write result this is: the written file's path below the git root is not UTF-8; git
  cannot list the checkout to count the key's holders; git lists the checkout but not the
  written file (git ignores it, or it lies in a nested repository); or, for a lifecycle
  `create`, which has already refused every other holder of the key and so asks only
  git's ignore rules, the rules say the new file is ignored, or the repository or its
  rules cannot be read. For a read it is a document of a past tree in
  `workspace_state_at` that is not held under that key now. The lifecycle check does not
  see a nested repository: a lifecycle `create` into one drops `id` although git does not
  list the file
  (`docs/issues/2026-11-20-a-lifecycle-create-in-a-nested-repository-drops-id-so-its-key-addresses-nothing.md`).

The rule covers `doc(get)`, the items of a structured `doc(find)` and the bugs its claim
hint lists, the items of `librarian(workspace_state_at)`, `doc(state_at)`, `doc(graph)`,
`doc(event_list)`, and the results of `doc(create)`, `doc(update)`, `doc(link)`,
`doc(augment)` and `doc(append_entry)`:

- A field that holds references holds one string per document: the key where the
  document's object would drop its `id`, else the id. These are the `src` and `dst` of a
  `graph` edge, the `artifact_id` of a `graph` event node, and `supersession_chain` in
  `state_at` and `workspace_state_at`, which lists only superseded documents whose key
  one document holds (`supersession_keys` lists every key the relation names). A `graph`
  artifact node is `{node_type, key}`, with `id` by the rule.
- A `mutates` form, in `event_list`'s `mutates_artifacts` and in `graph`'s `mutates`
  edges, shows the bare key when exactly one document holds it, else the form's own text.
- `state_at` names its subject by `key`, and by `id` by the rule; it has no `rel_path`.
- `update` answers `{key, updated}`, with `id` by the rule.
- `link` and `augment` answer `{status, key, rel_path}`, with `id` by the rule. A
  `supersedes` link names the destination the same way, at the top level and in
  `superseded`.
- In an `append_entry` answer `id` is the entry token, and `artifact_id` (the ledger's 16-hex
  id) is kept only where the key cannot address the ledger.
- `get` by a 16-hex id adds `id_note`, which names the key to pass instead, when the key
  addresses the document.

Every `id` field also takes a key or `[[key]]` as input. In a repository that has opted in,
`update`, `move`, `delete`, `augment`, `append_entry`, `event_create` (with the keys in its
`event`), `link` and `rekey_prefix` resolve a key over the derived index (see
[Writing through the derived index](#writing-through-the-derived-index)). They are refused in
a repository that has not opted in. `gather` resolves a key over the old catalog, on the
derived path too. A key resolved over the old catalog is refused, with a remedy that names `reindex` and the 16-hex id, when the old catalog
holds no row with the key, holds the key in two or more rows (a stale row beside the live
one), or holds it in one row whose file is not on disk, neither at the row's path nor at
that path in the session's checkout. The derived read showed no id for that document: run
`reindex`, then retry the write by key. A lone stale row whose file still exists at the
row's path is not caught: the write goes to that file, not to the one the derived index
names. A read by key is not refused for a missing file: on the old path `get` answers
with `body_error`. Write resolution over the old catalog is the open part of
`docs/issues/2026-11-20-a-lone-stale-old-catalog-row-resolves-a-key-to-the-stale-id-so-a-write-by-key-reaches-a-dead-row.md`
(bug 9cc05c1207754967).

**The old path.** A repository that has not opted in reads the old catalog. Its outputs
keep `id` and `abs_path` wherever they have them, and its reads gain no `key` or
`rel_path`.

**What still shows a 16-hex id or an absolute path on the derived path**, and the plan
that removes it:

| Output | Plan |
|---|---|
| `doc(find)` with `semantic`, and `matched.retrieve` | E5 |
| `librarian(context)` and its `anchor_id` | E5 |
| `doc(get)` `links` (`src_id`, `dst_id`) and the hex echo in `id_note` | E6 |
| `artifact_id` in `gather`, `refresh` and `list_stale`; `goal_aggregation` | E6 |
| `move` results (absolute paths); `requested_id`; `shadow_id` | E7 |
| `doctor` and `audit_log` ids | E8 |
| `tracker_id` in `constitution-check` | no plan names it |
| the `scope` block of `doc(find)` and `librarian(workspace_state_at)`: the session's project folder and git root as absolute paths, a checkout and not a document | no plan names it |

A document whose key is `null` or shared keeps its `id` in every output until it is
renamed: `codescout key-gate` lists those names, and step 2 of the cutover renames them.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | The run did what it was asked, whatever it found. |
| `1` | `export` refused some files, or could not keep a report file. |
| `2` | The run did not run. The output gives the reason on one line. |

`plan` and `build` use `0` and `2`. A refusal before the first write always gives
`2`. These cases refuse:

- no old catalog;
- a side file beside the old catalog;
- a changed old catalog;
- a `repo.toml` or a `key-space.toml` in `HEAD` that does not parse;
- no git repository;
- a held project write lock (`export`);
- a link, a directory, a hard link (on Unix) or a tracked file at `.codescout/derived.db`
  or a side file, or a `.codescout` that is a link, is not a directory, or is not the
  directory of this checkout (`export` and `build`);
- an export that is not committed (`build`);
- a `HEAD` that moved after the plan (`build`);
- a repository that does not ignore `.codescout/derived.db` and its side files
  (`build`);
- a `.codescout/derived.db` that is not a new catalog, that a newer codescout made,
  or that cannot be created or opened (`build`);
- a file or git state that the tool cannot inspect (`build`).
