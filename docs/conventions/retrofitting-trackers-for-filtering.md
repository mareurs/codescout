# Making a Tracker's Entries Filterable

Entries that repeat (`F-N`, `U-N`, `W-N`, roadmap items) are queried by metadata (status,
category, severity, …). Codescout does not write augmentation params, so `params`, `params_path`
and `entry_collection` are refused on every write, and a structured array in `params` is not a way
to make a tracker filterable.

## Procedure

1. **Put the entries in a box.** A box entry carries its fields in frontmatter and is created with
   `codescout box <key> add`. `codescout box <key> find "<words>"` and the box's filter verbs query
   it; `codescout box` shows the boxes and `codescout box <key>` the rules of one.
2. **Move an existing ledger** with `codescout trackers` (the `migrating-trackers` skill), which
   turns each `## X-N` section into one entry file.
3. **A tracker that is still prose** keeps `## X-N — <title>` sections: `append_entry` (no
   `entry_collection`, with `anchor_heading` + `title` + `body`) allocates the id and writes the
   section.

A tracker whose augmentation still holds params from before is read with
`doc(get, id, entry_filter={…})`; the filter syntax below applies to that read.

## Filter syntax

`entry_filter` uses the same AST as `doc(find)`'s `filter`:

- Leaf: `{field: {op: value}}` — ops `eq`, `ne`, `in`, `nin`, `gt`, `lt`,
  `gte`, `lte`, `contains`, `prefix`.
- Composite: `{and: [...]}`, `{or: [...]}`, `{not: {...}}`.

Note the entry-grain engine matches `contains` case-insensitively (ASCII), the
same as SQLite `LIKE` on the `find` side. A field absent from an entry never
matches a leaf op. (One documented divergence from the SQL engine:
`{not: {<leaf over an absent field>}}` — the in-memory engine treats the absent
leaf as `false` then negates to `true`, whereas SQL's three-valued logic would
exclude the row. Keep `not` over fields your entries always carry.)

## Notes

- Mutate a body with `doc(action="update", patch={body_edits: […]})`, never a wholesale `body`
  overwrite; the 50% body-shrink guard exists to catch exactly that.
- Keep the `## X-N — <title>` heading on every entry: it is what a citation binds to.
