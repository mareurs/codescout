# Tracker Conventions

A box is `docs/boxes/<box>/`; each collection, `<box>/<collection>/`, has a `readme.md` and one file per entry. `codescout box` lists them, `codescout box <box>/<collection>` shows one, `codescout box help` the verbs. An old layout is refused: `codescout box help migrate`.

A file directly under `docs/trackers/` is not a box: use the `doc` tool.

## Citing

- `[[key]]` cites a document, `[[key:TOKEN]]` one of its entries. A bare token is safe only inside its own document. `[[repo/key]]` and `[[repo/key:TOKEN]]` cite across repos.
- A key is a lowercase file stem; `readme.md` takes its folder's name (a collection's: `<box>-<collection>`).

## Two entry lines the server reads

- `**Valid:**` says how a claim decays: `invariant`, `dated YYYY-MM-DD` or `conditional — <event>`. Another value is refused; no line means `dated <its last commit>`.
- `**Rests on:**` names the proof: an ADR, a decision or a principle, not a `path:line`.

Both are read at line start, never in a fenced block.
