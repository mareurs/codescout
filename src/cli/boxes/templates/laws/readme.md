---
lifetime: ledger
singleton: false
summary: rules and traps of a repository, each anchored at the files it is about
box: knowledge
collection: laws
version: 1
type: law
key_style: name
commit: new-entries
hot_cap: 12
---

# {title}

Repository-wide rules and traps. Each one cost real time, and the next session should know it before it edits the files it is about.

## What goes in

- A `law` is a rule that the repository keeps: do this, never that. `add` files a law.
- A `gotcha` (`--kind gotcha`) is a trap: a behaviour that surprises, with its cause and the way round it.
- One fact per entry. An entry that names no file, command or identifier is not yet a law.
- A rule of one work stream belongs in that stream's box.

## How an entry lives

The verbs below follow `codescout box <key>`.

- A new entry is `new`, and the hot view shows it until someone confirms it.
- After you checked that it holds: `enforce <entry> '{"fields":{"revisit_by":"YYYY-MM-DD"}}'`, about 90 days out.
- Anchor each entry at its files (`--anchor <path>` or `<path>#<symbol>`): a codescout call that names one shows the entry's title once per agent. A second entry on an anchored file is refused unless its JSON holds `"distinct_from":["<key>"]`.
- Replaced by a newer one: `close <entry> superseded`. No longer applies: `drop <entry> --text reason -`.

## Size

An entry is at most 8192 bytes. A larger `add` is cut at its `## ` headings into an index entry and one child per section; with no such headings it is refused. An `edit` past the cap is refused: move a section to a new entry and link it.

## Entry template

**Rule:** do this, never that; for a trap, the behaviour that surprises.

**Why:** the cost or the cause, with the file, command or identifier it is about.

**How to apply:** the action to take, or the way round the trap.
