<!-- @seg box-definition -->
# Tracker Conventions

A box is `docs/boxes/<box>/`; each collection, `<box>/<collection>/`, has a `readme.md` and one file per entry. `codescout box` lists them, `codescout box <box>/<collection>` shows one, `codescout box help` the verbs. An old layout is refused: `codescout box help migrate`.

<!-- @seg non-box-file-uses-doc-tool -->
A file outside `docs/boxes/` is not a box: use the `doc` tool.

<!-- @seg citing-key-forms -->
## Citing

- `[[key]]` cites a document, `[[key:TOKEN]]` one of its entries. A bare token is safe only inside its own document. `[[repo/key]]` and `[[repo/key:TOKEN]]` cite across repos.
<!-- @seg citing-key-is-file-stem -->
- A key is a lowercase file stem; `readme.md` takes its folder's name (a collection's: `<box>-<collection>`).

<!-- @seg entry-lines-valid -->
## Two entry lines the server reads

- `**Valid:**` says how a claim decays: `invariant`, `dated YYYY-MM-DD` or `conditional — <event>`. Another value is refused; no line means `dated <its last commit>`.
<!-- @seg entry-lines-rests-on -->
- `**Rests on:**` names the proof: an ADR, a decision or a principle, not a `path:line`.

<!-- @seg entry-lines-read-at-line-start -->
Both are read at line start, never in a fenced block.
