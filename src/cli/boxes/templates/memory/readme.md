---
lifetime: ledger
singleton: false
summary: repository memories in agent-chosen categories, anchored and capped
box: memories
version: 1
type: memory
key_style: name
commit: new-entries
hot_cap: 12
---

# {title}

Repository memories for this category. Each entry holds one durable subject the next session should know before editing the files it is about.

## What goes in

- One subject per entry. Use `--tag <topic>` for small or cross-cutting themes instead of creating a tiny category.
- Make a new category with `codescout box new memory <category> --title "<title>"`, a nested one with `codescout box new memory memories/<group>/<category> --title "<title>"`.
- Rules and traps belong in `knowledge/laws`, and decisions in `knowledge/adr`.

## How an entry lives

The verbs below follow `codescout box <key>`.

- A new entry starts as `new`, and the hot view shows it until confirmed.
- After checking that it holds: `confirm <entry> '{"fields":{"revisit_by":"YYYY-MM-DD"}}'`.
- Replaced by a newer entry: `supersede <old> --title "<title>" --text body -` (or `close <old> superseded` when replacing with an existing entry). No longer applies: `drop <entry> --text reason -`.
- Anchor an entry to files or symbols with `reaffirm --anchor <path>` (or `<path>#<symbol>`).

## Size

An entry is at most 8192 bytes. A larger `add` auto-splits at its `## ` headings into an index entry and one child per section; with no such headings it is refused. An `edit` or `now` that grows an entry past the cap is refused: move a section to a new entry and link it.
