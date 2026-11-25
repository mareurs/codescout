# The harness of this repository

The harness is everything under `.codescout/` that makes a session in this repository work: the memories, the verbs, the system prompt and the configuration.
`codescout box` is the entry point: a short view that routes to every box.
`codescout box add` files in `runtime/runtime`, the root ledger, anything that no other box takes.
Each box in the view says what it takes.

This file is the index of the root box. It says what lives where. It lists no entries and no verbs.

## What is committed

Commit these:

- `memories/`: the codescout memories of this repository.
- `box/scripts/`: the verbs of the boxes. `box/templates/`: the templates of this repository.
- `system-prompt.md`: the project text added to the server prompt.
- The configuration files, for example `key-space.toml` and `librarian.toml`.

Do not commit `box/state/`, the databases (`*.db`), the logs and the locks. They are regenerable.

## Making a box

`codescout box new` lists the templates. `codescout box new <template> <box>/<collection> --title "<title>"` makes a collection, and its box when it is missing, and prints the commit line.
A template is a folder with a `readme.md`. It can also hold verbs and their tests. Put the templates of this repository in `.codescout/box/templates/<name>/`.

## Adding a verb

Write the verb as `.codescout/box/scripts/<box>/<collection>/<verb>.py`. A verb of the root box goes in `.codescout/box/scripts/<verb>.py`.
Write its test in the `tests` folder beside it, named `test_<verb>.py`.
Do not give a verb the name of a core verb. `codescout box help` lists them.

## More

`codescout box help` lists the verbs. `codescout box <box>/<collection>` opens one collection: its rules, its verbs and its hot view.

## Safety

A verb is a script. It runs with the rights of the user, so read a verb before you run it.
