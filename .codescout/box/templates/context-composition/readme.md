---
box: context-engineering
collection: composition
lifetime: ledger
singleton: false
summary: "the graph of prompt pieces: fragments, the features they give, and what needs or excludes what"
version: 1
entry_kinds:
- fragment
- feature
anchored_kinds:
- fragment
judged_kinds:
- fragment
shared_anchor_kinds:
- fragment
statuses:
  current: open
  superseded: terminal
  dropped: terminal
relations:
  provides:
    to_types:
    - feature
    to_status:
    - current
  requires:
    to_types:
    - fragment
    to_status:
    - current
initial_status: current
commit: new-entries
key_style: dated
hot_cap: 12
---

# {title}

The graph of the prompts of this repository: which piece of which prompt does which job, and which pieces need or exclude each other. Read it to compose a new prompt from pieces that already work. The text of a piece stays at its anchor; an entry here describes it and links it.

## Nodes

- `fragment`: one piece of a prompt file that is copied or dropped as a unit. It is a `<!-- @seg name -->` segment, or a Rust const. Anchor it: `--anchor path.md#@segment` or `--anchor path#CONST`. Body: `**Holds:**` one line on what the piece says.
- `feature`: a capability that a prompt can have, for example "verifies at the bytes". The title names it. The body says in one line how a reader can tell that a prompt has it. A feature has no anchor.

## Edges

One relation line each, at column 0, with `[[key]]` targets. A target may continue on the next lines until a blank line.

- `**Part of:**` the `context-engineering/context-map` surface entry that holds the piece (a fragment).
- `**Provides:**` the feature that the piece gives (a fragment).
- `**Requires:**` a fragment that must come with it.
- `**Conflicts with:**` a fragment that must not appear with it.

`**Provides:**` is optional: a fragment without it is reachable by `requires` only.

## Anchors

- Anchor a segment as `path.md#@segment`; the hash covers the text of that segment alone.
- Two fragments may share an anchor (`shared_anchor_kinds`).
- A migrated fragment's text is its file `files/<entry-key>/<segment>.md`, and the fragment anchors that file (no `#`). To change the text, edit that file.
- On supersede, `git mv` the text file into the new entry's folder in the same commit. On drop, delete its segment (the `@seg` and `@box` lines) from the source and `git rm` the text file in the same commit.
- When `check` names a drifted fragment, re-read its text and the surfaces it is part of. Then `reaffirm` the entry if it is still true, or `supersede` it with a new one.

## Verbs

- `graph [<key or word>] [--rel R]...`: the edges around one entry, or the out-edges of every live entry.
- `neighbors <key> [--in|--out|--both] [--rel R]... [--depth N]`: the entries within N hops.
- `path <from> <to> [--rel R]... [--depth N]`: the shortest chain of edges between two entries.
- `compose <feature>...`: the fragments that give those features, with their text, in order.
- `check`: the graph's own findings.

`graph`, `neighbors` and `path` take `--rel`, which repeats and replaces the default rels. `--rel any` walks every edge, citations included.

## Not here

- The text of a prompt not yet migrated: it stays in its source file.
- A decision with its alternatives: `knowledge/adr`.
- A tool description: it is outside this graph.

## How an entry ends

- `superseded`: a newer entry replaces it. The body names it.
- `dropped`: the piece no longer exists. The body says why in one line.
