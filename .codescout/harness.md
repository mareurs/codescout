# The harness of this repository

The harness is everything under `.codescout/` that makes a session in this repository work: the memories, the system prompt and the key space.
`codescout box` is the entry point: a short view that routes to every box.
`codescout box add` files in `runtime/runtime`, the root ledger, anything that no other box takes.
Each box in the view says what it takes.

The five default boxes (`codescout`, `quality`, `knowledge`, `runtime`, `knowledge-log`) each state in their readme what they take.

`codescout box <box>` opens one box, and `codescout box <box>/<collection>` (or the collection's bare name, when one box holds it) one collection with its readme, hot view and verbs. This file is the index of the root box: it says what lives where and it lists no entries. Each section below is a summary; the full rules are in [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), under the same heading.

## What is committed, what is regenerable

Committed:

- `memories/`: the codescout memories of this repository. `projects/`: the memories of the other projects of this workspace (the example projects and the crates).
- `box/templates/`: the templates of this repository. The verbs are not here: they live in the boxes ("Add a verb").
- `py/requirements.txt`: the manifest of the Python environment, when the repository has one.
- `key-space.toml`, `librarian.toml`, `repo.toml`, `requirements.toml`: the configuration.
- `system-prompt.md`: the project text added to the server prompt.
- `measurements/`: recorded evidence.

Regenerable, and not committed: the databases (`*.db`), the logs and the locks, which `.gitignore` names, and `box/state/<box>/<collection>/`, the state of the verbs (a box verb's state is `box/state/<box>/.box/`), which holds its own `.gitignore`. The Python environment is outside the checkout, in `<state dir>/codescout/venvs/<project key>/`; `codescout py status` shows it.

## The core verbs

Every box has fifteen verbs that the binary answers itself: `add`, `check`, `close`, `decisions`, `edit`, `end`, `find`, `help`, `list`, `now`, `promote`, `reaffirm`, `show`, `supersede` and `timeline`. `codescout box help` prints the core card, `codescout box help <verb>` gives the flags of each, and `codescout box <box>/<collection>` prints a collection: its declarations, its own verbs, its hot view and its rules. The fifteen names are reserved verb names in every box, and no box is named so: they are reserved keys, as `help`, `new` and `scratch` are.

Without a key, the root commands of `codescout box help` act on the root ledger `runtime/runtime`, and `codescout box runtime/runtime <verb>` is the same ledger as a normal collection view. The commands that name no box are `new`, `mv`, `migrate`, `flush`, `scratch` (this session's notes, outside git), `changes` (the entries that changed since this session last asked) and `at <path>` (what rests on a file, for harness hooks); `codescout box help <command>` gives the flags of each.

The rules around the verbs (filters and `rank:`, `promote`, `end`, `supersede`, writes from a linked worktree, usage rows): [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), § The core verbs.

## The files of an entry

An entry owns files in two folders of its collection: `files/<entry-key>/` is committed with the entry, `.hidden/<entry-key>/` never is. `add --attach F` and `edit <entry> --attach F` copy a file in; `--hidden` picks `.hidden/`. When git does not ignore `.hidden/`, `box new`, the skeleton, the first `--attach --hidden`, and a `promote` that moves hidden files add the root `.gitignore` line `.hidden/` and print its commit line. A script kept in either folder runs with `codescout py <path>`; it is no verb. `promote` moves the files with the entry, `end` leaves them where they are, and `check` reports a `files/` folder with no entry and a broken `files/` link.

A collection readme may declare a file contract per entry kind and `type: ref` fields; `codescout box <box> check` reports a breach. The format and the gates: [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), § The files of an entry.

## Making a box

A box lives in `docs/boxes/<box>/`, and each of its collections in `docs/boxes/<box>/<collection>/`. Code outside codescout never builds a box path: it reads `dir` from `codescout box --json`.

`codescout box new` lists the templates. `codescout box new <template> <box>/<collection> --title "<title>"` makes the collection from one, and the box with its readme when the box has none, and prints the commit line. A collection that says `type: bug` (or `task`, `decision`, `law`) takes the type's keys and natural verbs from the binary; `codescout box help` lists them. A template is a folder; `.codescout/box/templates/<name>/` holds this repository's. Roles, bundles, the checks of `box new` and moving documents: [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), § Making a box.

## Add a verb

Write the verb as `<verb>.py` in a `scripts/` folder: `docs/boxes/<box>/<collection>/scripts/` (a collection verb), `docs/boxes/<box>/scripts/` (a box verb) or `docs/boxes/scripts/` (a root verb). It reads through `codescout.doc.*`, writes only through the door, takes its address from `codescout.box.key()`, has its test in `scripts/tests/test_<verb>.py`, and does not take a core name (the fifteen of the card). Run it as `codescout box <box>/<collection> <verb>`. The scripts index, the helper module and maintenance: [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), § Add a verb.

## Commit, check

A collection readme with `commit: new-entries` makes a verb commit the entries it created. With `commit: batched` each write is recorded and `codescout box flush` commits them at the end of the turn. `codescout box <box>/<collection> check` reports the findings of a collection (exit 0 none, 1 findings, 2 not shown). The flush exit codes, the `stuck:` states and what to do for each: [`docs/conventions/box-harness-reference.md`](../docs/conventions/box-harness-reference.md), § Commit, check.

## Platforms

`codescout box` is supported on Unix. It is not supported on Windows for now. The commit step runs `git` as a process and quotes each path as one word of a POSIX shell command line (`quote_path` in `src/cli/boxes/commit.rs`). The tests of that step that need a symbolic link, a unix file mode or raw file-name bytes are `#[cfg(unix)]`, so they do not run on Windows. No run of `codescout py`, `codescout call doc` or `codescout box` on Windows has been made. Revisit this line when that run is made.

## Safety

A verb runs with the user's full rights. Whoever clones a repository and runs `codescout box <box>/<collection> <verb>` runs that repository's code, and the permission prompt of the harness and code review are the only gates. A permission rule that allows every `codescout box` call allows every script in the repository.
