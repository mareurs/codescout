# Entry Citations (`append_entry`, `entry_cite`)

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

Trackers whose entries carry monotonic ids — `F-1`, `W-7`, `T-21` — can allocate
the next id atomically and cite each other at entry grain rather than only at
file grain.

> Codescout writes no augmentation params: `append_entry` with `entry_collection` is refused,
> and a tracker's repeating records live in a box (`codescout box <key> add`). The
> `entry_collection` forms below describe the params rows a ledger may still hold, and are
> read-only history; the prose-ledger forms are the ones that write.

## The allocation problem

A tracker's ids live in two places at once: the structured rows in the
augmentation's `entry_collection` array, and the markdown body that renders
them (headings, index tables). Hand-picking "the next integer" means reading
one of those, and whichever you read can be behind the other — a body that ran
ahead of params reissues an id that a heading already claims.

```text
doc(action="append_entry",
         id="<tracker-id>",
         id_prefix="F",
         title="...", body="...", anchor_heading="## History")
```

The server computes the next id as one past the largest id the ledger's body and its
committed `entry_high_water_<PREFIX>` mark hold. It writes the entry into the markdown as a
`## F-N — <title>` section before `anchor_heading` (the only shape that defines a citable token),
in the same call; a call with some but not all of `title`, `body` and `anchor_heading` is refused
and allocates nothing.

Use this instead of a read-then-write for any monotonic-id tracker.

## Ledgers, and entries that live in prose

The call above writes an entry as a `## F-N — <title>` body section; it takes no
`entry_collection`. Most numbered surfaces in a codescout repo are of this kind: their
entries are `## R-42 — <title>` body sections. Those are **ledgers**, and a ledger is a much
narrower thing than a tracker — an artifact that owns an id namespace.

Declare one in **frontmatter**:

```yaml
entry_prefix: R          # or a sequence, for a ledger owning two namespaces:
entry_prefix:            #   a session log carrying both F-N frictions and W-N wins
  - F
  - W
```

Frontmatter because it travels with the file: a declaration kept anywhere else is absent in a
fresh clone, and every `append_entry` there fails.

Then **omit `entry_collection`** to reserve an id without writing anything:

```text
doc(action="append_entry", id="<ledger-key>", id_prefix="R")
→ { "id": "R-42", "reserved": true, "section_written": false,
    "body_max": 41, "frontmatter_max": 41,
    "key": "<ledger-key>", "rel_path": "docs/…",
    "next_step": "… Add the section as `## R-42 — <title>` …" }
```

The reservation is the file's committed mark, written into the ledger's frontmatter under the
checkout write lock, so a concurrent session reads it and gets `R-43`. That is what makes it safe
to write the body in a **separate** call — and it is the property a bare "next free index" lookup
does not have. The response reports the two inputs the counter is derived from, and the hint
names the heading level **this** ledger's existing entries use rather than assuming one.

### The counter travels with the repo

A ledger carries its own high-water mark in committed frontmatter, one key per namespace,
written by the allocator:

```yaml
entry_prefix: HY
entry_high_water_HY: 11
```

Do not hand-edit it downward, and do not drop it when compacting. It is the input that
survives compaction — the live body's maximum *falls* when entries move to an archive
companion — and it travels with the file through a fresh clone and a `doc(action="move")`.
Without the committed mark a compacted-then-archived ledger reissues `HY-1`, and because the
resolver binds a token to its sole **active** definer, every historical citation silently
re-points to the new entry with no dangling or ambiguous count moving.

When the committed mark leads the live body, the reservation says so in words: that state means
the ledger was compacted, and it is expected rather than drift.

### In a linked worktree

In a linked worktree session `append_entry` allocates from the worktree's own file of the ledger.
A call, with or without `cites`, makes no row anywhere: it writes the worktree's file and changes no
row of the main checkout. An entry id is
ledger-wide state, so two worktrees that each append to the ledger can issue the same number. The
merge of their branches shows it: a conflict where both put the section at one anchor, or, where the
anchors differ, two definers of one token, which `doctor` reports as `entry_defined_twice`.
Appending from the main checkout (`workspace=<main root>`) keeps one ledger file for the allocator
to read.

## Citing another entry

Pass `cites` alongside the entry:

```text
doc(action="append_entry",
         id="<tracker-key>",
         id_prefix="W",
         title="...", body="...", anchor_heading="## History",
         cites=["plan", "plan:T-3", "docs/issues/2026-08-01-foo.md"])
```

Each ref is resolved as one of:

- a key (`plan` or `[[plan]]`): the one document of the checkout's derived index with that key,
  written `[[plan]]`;
- an entry (`plan:T-3`): that entry of the document, written `[[plan:T-3]]`; an entry the document
  does not hold is refused;
- a unique `rel_path`: a suffix of it made of whole path segments is enough (`issues/2026-08-01-foo.md`,
  not `01-foo.md`).

A key form that no document holds is tried as a path. A 16-hex id is refused: name the document by
its key. The call writes the ledger's file only: the cites are written as the `**Cites:**` line of the section,
and the checkout's derived index reads that line as an edge. No `entry_cite` row is written.
**An unresolvable or ambiguous ref
aborts the whole call**: a bare entry id such as `F-12` names no document and is refused as
unresolved, and a suffix that matches several documents is refused as ambiguous (give a longer
path). The system declines to guess which document you meant rather than recording a wrong edge,
because a wrong edge silently pollutes every context pack that walks the graph.

A prose ledger (no `entry_collection`) takes `cites` the same way when the call also
writes the section (`title`, `body` and `anchor_heading` together): the citations land in
the section as a `**Cites:**` line, which the derived index reads as the same edges. Without a section there is no
text to carry them, so the call is refused with nothing reserved.

## Reading them back

```text
doc(action="get", id="<tracker-id>", include_links=true)
```

surfaces `entry_cite` edges alongside artifact-level links.

## Relationship to `link_scan`

`cites` is the *write-time* path: you know the reference as you create the
entry. [`link_scan`](link-scan.md) is the *report* path: it lists the citations in
prose that do not resolve. Do not create these edges by hand with
`doc(action="link")`.

## Where this lives

`src/librarian/tools/append_entry_derived.rs` (`resolve_cite`: the key, entry and path forms
over the checkout's derived index, and the `**Cites:**` line) and
`src/librarian/tools/append_entry.rs`.

## Related

- [link_scan](link-scan.md)
- [tracker_design](tracker-design.md) — archetypes for trackers with prose entries
- [Augmentation: params_schema](augmentation-params-schema.md)
