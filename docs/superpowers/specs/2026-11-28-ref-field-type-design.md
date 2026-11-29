---
anchors:
- src/librarian/lifecycle/refs.rs#evaluate sha256:041eefc25f8ad3f1bc8587ef00d912554d38f694b2959b9126a63ccb2dca9514
- src/librarian/lifecycle/schema.rs#FieldType sha256:9ea758ab735ea443dddf6ddbb68d0635ee8af44f76b37e488474984b653c1ac2
- src/librarian/tools/create_lifecycle.rs#entry_mode sha256:11d38aa4b4d2295c3e23623f02926d1966526e9c56ff8eaa2f4c966557c2c209
- src/librarian/tools/lifecycle_update.rs#entry_update sha256:6427d8cc67bcb0749a27e5add41e9b02142b3132b846b4fb05d5d6f17713eefe
- src/librarian/lifecycle/refs.rs#RefProblem sha256:408ce54dbfcbdb97041f4332965761d1e8732db75a160901c016acdae7d33802
---

# The `ref` field type: an entry names an entry of another collection

Date: 2026-11-28. Status: draft for approval. Part 3b of the self-contained box work.
Parent: `2026-11-27-self-contained-box-design.md` ("Related work, not in this design").

## Intent

A collection must be able to say that a field holds the key of an entry in another collection,
and that this entry must have one of some statuses. Then `check` can prove that the citation holds
today, and flag it when it stops to hold.

The first user is the eval-harness box of `extended-crawler`. Its `statistics.case_set` must name
`live-cases` entries whose status is `labelled`. Its `test-runs.used_for` must name a `statistics`
entry. Today both are free text, and `check` cannot read across folders.

## Goals

- A readme declares a field of type `ref` with a target collection and an optional status list.
- A write is refused when a `ref` value names no entry, or an entry of another collection, or an
  entry whose status the field does not allow.
- `check` flags a `ref` that stopped to hold, for example a case that left `labelled` after a
  statistics entry cited it. This is the "flag it" ruling of the operator.
- One rule serves the CLI route and the MCP route (`memory(box=...)`) from the first commit.

## Non-goals

- Number and date field types (part 3a).
- The bug about entries committed before their collection readme (part 3a).
- Box-to-box relation lines (horizon entry `2026-11-18-box-to-box-edges-are-relation-lines-in-the-readme`).
- A `ref` to a file, to a URL, or to another repository.
- A cascade: closing a target never edits the entries that cite it.
- Conversion of the `extended-crawler` box. It lives in another repository. Its readme becomes
  `type: ref` only when its owner edits it; then `check` flags each old free-text value. No
  tolerance for old values is built.

## Anti-goals

- A write gate that disagrees with `check` for the same input. Part 2 had two such cases.
- A second place that knows the rule. A rule in a CLI module repeats the part 2 route gap.

## Approaches

| | What | Cost |
|---|---|---|
| A (chosen) | `ref` is a field type. One evaluator in `librarian::lifecycle`. `check` and every write route call it. | The evaluator loads the target collection's folder. |
| B | Same field type, enforced only by `check`. | The agent learns of a typo one call late. |
| C | A relation line `Cites: [[key]]` in the body. | `find` and `list` cannot filter on it. The peer needs data. |

A costs rule 1 of the iron law (simplicity) a little: a new field type is a new surface. It buys
rules 2 and 5: an agent writes a key and gets the answer in the same call.

## The readme

```yaml
fields:
  case_set:
    type: ref
    to: live-cases        # the target of `resolve`: an address <box>/<collection> or a bare name
    status: [labelled]    # optional; absent means any status
    many: true            # optional; true means a list of keys, default false
```

`FieldType::Ref { to: String, status: Option<Vec<String>>, many: bool }` joins `Scalar`, `Enum`,
`List` in `src/librarian/lifecycle/schema.rs`. `parse_fields` reads it and refuses a `ref` with no
`to`, an empty `status`, a `status` that is not a list of strings, or a `many` that is not a
boolean. `Display` prints `ref to <to>`.

The statuses named in `status` are checked against the target collection's declared statuses
when the target loads, not when the readme parses (the parser reads one readme only).

## The value

The value is the entry key as a string, for example `2026-11-27-case-acme-board-page`. With `many`,
it is a list of such strings. A declared `ref` field is optional, like every other field: an entry
may leave it out, and `check` does not flag the absence.

The write stores the bare key. `evaluate` returns the problems and the normalized fields, so the
same function strips a `[[key]]` wrapper and names it in one line ("understood"). A fragment is not
accepted: it is ambiguous across collections. This is a call of the author of the design (iron law 6).

## The rule

One function, in a new module `src/librarian/lifecycle/refs.rs`:

```
evaluate(root: &Path, schema: &CollectionSchema, fields: &Map<String, Value>) -> Result<Map<String, Value>, Vec<RefProblem>>
```

It reads each `ref` field of `fields` and ignores every other field. For each key it loads the target with `resolve` and
`load_collection_dir`, then reports one `RefProblem` per failure. On success it returns `fields`
with each `ref` value as a bare key.

- `TargetCollection`: the readme's `to` resolves to no collection, or to an ambiguous one.
- `NoEntry`: no entry (live or archived) has this key in the target collection.
- `StatusNotAllowed`: the entry exists and its status is not in `status`.

A target collection is loaded once per `evaluate` call, however many keys name it. A target that
cannot be read is a `TargetCollection` problem, never a panic.

## Where it runs

- **Writes.** The gate runs at the one point both routes share: the librarian handlers
  `entry_mode` (`src/librarian/tools/create_lifecycle.rs`) for a new entry and `entry_update`
  (`src/librarian/tools/lifecycle_update.rs`) for a change. The CLI reaches them through
  `file_entry_in`, `box_set` and `box_close_with` in `src/memory/intent/boxes.rs`, and the MCP route
  reaches the same functions. The gate checks only the `ref` fields that the write sets. A write
  that sets none (a `close`, a `now`, a title change, a `promote`, which files its target with no
  fields) is never refused for a `ref`. The builder confirms these two handlers are the one point
  and names any route that bypasses them.
- **Check.** `codescout box <box>/<collection> check` adds the problems of every live entry
  (a status class that is not terminal, as `file_report` defines it), as `file_report` of part 2
  does. A problem is a finding: exit 1. A `ref` field that points at a collection that does not
  exist is a finding of the readme. A closed entry is not checked.

The gate and `check` agree on every value that a write sets. `check` also sees a value that
became unfit after the write, which no gate can see.

The refusal message has at most three lines: the field, the value, the reason, and the remedy that
names the target collection. It does not name the repository root.

## Constraints

- No change to the eight lifecycle checks in `CHECK_NAMES`. The ref findings join `check` the way
  the file findings did.
- Existing readmes parse as before: a field with no `type: ref` is untouched.
- `check` stays fast on a collection with no `ref` field: it loads no other collection.
- The refusal and the finding use one `RefProblem` text, so the gate and `check` cannot disagree.

## What is left to the builder

- The exact module wiring, the names of the finding strings, and the test layout.
- Whether `many` is better named `list`. Keep `many` unless the code of `FieldType::List` suggests
  a clash.
