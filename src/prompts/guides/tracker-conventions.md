# Tracker Conventions

A tracker is a box: a folder under `docs/trackers/ledgers/`, `streams/` or `temp/` with a `readme.md` and one file per entry. `codescout box` lists the boxes; `codescout box <key>` prints one box's rules, fields and statuses; `codescout box help` prints the verbs.

## Citing

- `[[key]]` cites a document, `[[key:TOKEN]]` an entry token in it; `[[repo/key]]` and `[[repo/key:TOKEN]]` cite across repositories.
- A key is a file stem in lowercase; a `readme.md` takes its folder's name.
- Cite another document's entry in the `[[key:TOKEN]]` form: a bare token can be ambiguous.

## Two entry lines the server reads

- `**Valid:**` says how a claim decays: `invariant`, `dated YYYY-MM-DD` or `conditional — <event>`. Another value is refused; no line means `dated <its last commit>`.
- `**Rests on:**` names the proof: an ADR, a decision or a principle, not a `path:line`.

Both are read at line start only; a line inside a fenced block is not read.
