# The harness of this repository

The harness is everything under `.codescout/` that makes a session in this repository work: the memories, the system prompt and the configuration.
`codescout box` is the entry point: a short view that routes to every box.
`codescout box add` files in `runtime/runtime`, the root ledger, anything that no other box takes.
Each box in the view says what it takes.

This file is the index of the root box. It says what lives where. It lists no entries and no verbs.

## What is committed

Commit these:

- `memories/`: the codescout memories of this repository.
- `box/templates/`: the templates of this repository.
- `system-prompt.md`: the project text added to the server prompt.
- The configuration files, for example `key-space.toml` and `librarian.toml`.

Do not commit `box/state/`, the databases (`*.db`), the logs and the locks. They are regenerable.

## Making a box

`codescout box new` lists the templates. `codescout box new <template> <box>/<collection> --title "<title>"` makes a collection, and its box when it is missing, and prints the commit line.
A template is a folder with a `readme.md` and an optional `scripts/` folder. Put the templates of this repository in `.codescout/box/templates/<name>/`.

## Adding a verb

Write the verb as `<verb>.py` in a `scripts/` folder: `docs/boxes/<box>/<collection>/scripts/` for a collection, `docs/boxes/<box>/scripts/` for a box, `docs/boxes/scripts/` for the root. `scripts/` may hold any file the verbs read; only a `.py` file directly in it is a verb. A `.ts` or `.sh` script that the collection keeps is listed in `scripts/index.md`.
Write its test in the `tests` folder of that `scripts/` folder, named `test_<verb>.py`.
A verb reads its address from `codescout.box.key()`.
Do not give a verb the name of a core verb. `codescout box help` lists them.

## More

`codescout box help` lists the verbs. `codescout box <box>/<collection>` opens one collection: its rules, its verbs and its hot view.

## Safety

A verb is a script. It runs with the rights of the user, so read a verb before you run it.
