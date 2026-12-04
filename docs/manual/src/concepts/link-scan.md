# `link_scan` — The Citations That Do Not Resolve

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

```text
librarian(action="link_scan")   # the report; write=true is refused
```

`link_scan` reports what is wrong with the citations of the project's checkout. Its
derived index holds every citation edge, derived from the files on each read, so
there is nothing to write: `write=true` is refused, and so is a `scope` wider than
`project`. To change an edge, edit the citing file.

## What the report holds

Each finding names its citing document by `key` and `rel_path`, with the `line`, the
`kind` of edge and the citation as written (`cited`).

| Array | Edge kinds it reads |
|---|---|
| `dangling` | `unknown_key`, `undefined_token` |
| `ambiguous` | `ambiguous_token`, `key_collision` |
| `cross_repo` | `cross_repo` |
| `malformed` | `malformed` |
| `legacy_forms` | per form: `hex_id`, `path_link`, `stem_token`, `double_qualified`, each item with the grammar form to use (`cite_as`) where the form names a keyed document; a `hex_id` names the document of this checkout whose path it is the hash of |

`counts` gives each total, `by_kind` (every citation the index holds, by edge kind) and
`truncated` per array. Each array carries up to 50 findings: page with
`findings_offset` and `findings_limit` until `counts.truncated` is false. The totals and
`by_kind` never depend on the window.

## What counts as a citation

The closed grammar: `[[key]]` for a document, `[[key:TOKEN]]` for an entry, and a bare
local token for an entry of the document that writes it. A bare token that names another
document's entry makes no edge and no finding. The forms the grammar does not take (a
16-hex id, a link to a document of the index, a `<stem>:TOKEN`, a `<a>:<b>:TOKEN`) are
`legacy_forms`. Code is literal: no form in code is counted.

- **Ambiguous** citations are reported, never guessed.
- A citation of an entry that exists only as an augmented-artifact `params` row (a `T-N`
  with no heading of its own) is dangling.

## Frontmatter is not a metadata block

The extractor skips frontmatter by an explicit byte-offset guard rather than
pulldown_cmark's `ENABLE_YAML_STYLE_METADATA_BLOCKS`, which pairs *any* two bare `---`
lines in a document as a YAML metadata block. Session-log trackers separate every entry
with a bare `---`, so roughly every other entry heading would be swallowed and never
register as a definition. If you write a custom extractor against these documents, this
is the trap.

## Where this lives

`src/librarian/tools/link_scan/` — `derived_report.rs` for the report, `extract.rs` for
token and definition detection.

## Related

- [Entry Citations](entry-citations.md) — the write-time counterpart
- [Audit Doc Refs](audit-doc-refs.md) — the lint for *stale* references, a
  different question from *which edges exist*
