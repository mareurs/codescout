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

Declare one in **frontmatter**, not in the catalog:

```yaml
entry_prefix: R          # or a sequence, for a ledger owning two namespaces:
entry_prefix:            #   a session log carrying both F-N frictions and W-N wins
  - F
  - W
```

Frontmatter because the catalog is machine-local and git-ignored: a declaration stored
only in the augmentation is absent in a fresh clone, and every `append_entry` there
fails.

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
A call without `cites` forks nothing: no shadow row, `worktree_fork` event or `worktree_of` link
appears. A call with `cites` rows the ledger for its `entry_cite` rows: where the main checkout
holds a row for the ledger it is forked into a shadow at the worktree path (with a `worktree_fork`
event and a `worktree_of` link); where it holds none, a row is inserted at the worktree path.
`merge_worktree` folds a shadow's events, links and observations onto the main row, then deletes the
shadow: the call's `entry_cite` rows are deleted with it and are not folded. An entry id is
ledger-wide state, so two worktrees that each append to the ledger can issue the same number. The
merge of their branches shows it: a conflict where both put the section at one anchor, or, where the
anchors differ, two definers of one token, which `doctor` reports as `entry_defined_twice`.
Appending from the main checkout (`workspace=<main root>`) keeps one ledger file for the allocator
to read.

## Citing another entry

Pass `cites` alongside the entry:

```text
doc(action="append_entry",
         id="<tracker-id>",
         id_prefix="W",
         title="...", body="...", anchor_heading="## History",
         cites=["F-12", "a1b2c3d4e5f60718", "docs/issues/2026-08-01-foo.md"])
```

Each ref is resolved as one of:

- a 16-hex artifact id of a document of this checkout's derived index (an id that only the old
  catalog holds, such as a document of another repository, is refused; cite a document of this
  checkout by its repo-relative path instead);
- a `<slug>:<local>` entry id — `slug` being the artifact's lazily-assigned,
  deduped, immutable slug (schema v9);
- a unique `rel_path`.

The ledger's file is written first, and the resolved refs become `entry_cite` edges right after it,
in one transaction; a failed edge write puts the ledger back. **An unresolvable or ambiguous ref
aborts the whole call** — the system
declines to guess which `F-12` you meant rather than recording a wrong edge,
because a wrong edge silently pollutes every context pack that walks the graph.

A prose ledger (no `entry_collection`) takes `cites` the same way when the call also
writes the section (`title`, `body` and `anchor_heading` together): the citations land in
the section as a `**Cites:**` line and as the same edges. Without a section there is no
text to carry them, so the call is refused with nothing reserved.

## Reading them back

```text
doc(action="get", id="<tracker-id>", include_links=true)
```

surfaces `entry_cite` edges alongside artifact-level links.

## Relationship to `link_scan`

`cites` is the *write-time* path: you know the reference as you create the
entry. [`link_scan`](link-scan.md) is the *derive* path: it reads prose that
already cites tokens and materializes the same class of edge after the fact.
Both are appropriate; neither should be hand-created via
`doc(action="link")`.

## Where this lives

`src/librarian/catalog/entry_cite.rs`, `src/librarian/tools/append_entry.rs`,
and the v9 migration (`artifact.slug` + the `entry_cite` table).

## Related

- [link_scan](link-scan.md)
- [tracker_design](tracker-design.md) — archetypes for trackers with prose entries
- [Augmentation: Templates &amp; Schemas](augmentation-render-template.md)
