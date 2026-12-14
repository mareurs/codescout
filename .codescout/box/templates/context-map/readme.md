---
box: context-engineering
collection: context-map
lifetime: ledger
singleton: false
summary: "one entry for each text an agent reads, anchored at the code that holds it"
version: 1
entry_kinds:
- surface
anchored_kinds:
- surface
judged_kinds:
- surface
shared_anchor_kinds:
- surface
statuses:
  current: open
  superseded: terminal
  dropped: terminal
initial_status: current
fields:
  reader: {type: scalar, required: true}
commit: new-entries
key_style: dated
hot_cap: 40
---

# {title}

The map of the texts an agent reads: who reads each one, when it arrives, what feeds it and what it must not hold. Read it to learn how a text reaches an agent and where to attach a new one.

## What a surface is

A surface is one text that reaches an agent: the server instructions, a tool description, a guide, a hint after a tool call, a refusal message, `CLAUDE.md`, a box readme. One entry holds one surface, or one group of surfaces that share a reader and a trigger.

## What goes in an entry

- Title: `<who> reads <what>, <when>`.
- `reader`: the part that reads the text, for example `every MCP client`, `a model after a tool call`, `every subagent`.
- Body, three lines:
  - `**When:**` the event that delivers the text, with the file and symbol of the code that sends it. Write no line number: it goes stale at the next commit of the file.
  - `**Fed by:**` what fills the text at run time (a config key, a status, a memory), with file and symbol.
  - `**Holds / Must not hold:**` what the text says, and what it must not say.
- Read the code before you write a line. A line you did not check against the code is a guess.

## Anchors

- Anchor each entry at the code that holds its text: `--anchor path#symbol`, `--anchor path.md#heading`, `--anchor path.md#@segment` or `--anchor path`. A `@segment` is a part of a prompt file that its `<!-- @seg name -->` line names; the hash covers its text alone (`src/prompts/README.md` § Segments). The file must be committed as it is.
- Anchor each const that holds text, and the function that joins them. A whole-file anchor names the entry for any change of the file. A function anchor misses a change of a const it reads. A const built with `include_str!` holds only the macro call, so anchor the included file or its headings as well.
- One text may have two readers, so two entries may share an anchor (`shared_anchor_kinds`).
- When `codescout box context-engineering/context-map check` names an entry, re-read the code. Then `reaffirm` the entry if it is still true, or `supersede` it with a new one.

## Not here

- A decision with its alternatives: `knowledge/adr`.
- A rule or a trap: `knowledge/laws`.
- A byte budget as a rule of its own: `src/prompts/README.md`. An entry may name the limit that its text must respect.
- A text outside this repository (a hook of the companion plugin): no anchor reaches it. Cite `<repo>:<sha>` and the path in the body.

## How an entry ends

- `superseded`: a newer entry replaces it. The body names it.
- `dropped`: the text no longer reaches an agent. The body says why in one line.
