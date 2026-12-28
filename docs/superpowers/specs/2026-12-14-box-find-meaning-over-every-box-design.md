# `box find --meaning` over every box — design

Date: 2026-12-14. Status: approved by the operator in conversation ("go").

## Intent

An agent or a script that wants the semantic answer over all boxes calls `codescout box find
--meaning "<query>"` once. Today that call is refused: "find --meaning searches one box; give its
key". The script then calls the command once for each of the ~56 collections, at about 1 s each,
and merges ranks that were never comparable.

Friction: `docs/boxes/quality/frictions/2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an.md`.

## Goals

- `codescout box find --meaning Q` with no key ranks the entries of every live collection with one
  `doc find`. The rank is global.
- `codescout box <key> find --meaning Q` for a box that holds several collections does the same over
  those collections. Today it is refused and names each collection.
- One model, one method: the refusal is replaced, no second command appears.

## Non-goals

- No change to `memory` (MCP): `box_query` keeps its answer.
- No filter by tag, kind or status for a meaning query (as for one box: ignored, with a note).
- Archived entries stay unsearched; closed entries are ranked and carry their status.

## Approaches

1. **Loop `box_query` over the collections.** Rejected: ~1 s each, so about a minute, and the ranks of
   different calls do not compare.
2. **One `doc find` with a `rel_path` prefix (`docs/boxes/`).** Rejected: boxes may live elsewhere,
   and it reads the readmes and files that are no entry of a collection that was not asked for.
3. **One `doc find` with an `or` of `rel_path contains <collection dir>/` (chosen).** Measured with all
   56 collection directories: 432-489 ms for three runs.

## Design

- `memory::intent::boxes`: `ranked_entries` takes a slice of boxes. The filter is the existing
  `{"rel_path":{"contains":"<dir>/"}}` for one box, and `{"or":[…]}` for several. An item belongs to
  the box whose folder is its parent. New `boxes_query(door, keys, query, limit) -> Value`: opens
  each key leniently (a key that does not open is listed, with its reason, as `not_searched`), makes
  one call, and answers `entries` (each with its `box`), `has_more`, `boxes`, `not_searched`,
  `unparsed`, `unread` and the coverage diagnostics of the page. `box_query` is the one-box case.
- `cli::boxes::read`: `find_many_by_meaning(root, targets, in_box, args, json)` (context, door, then
  `find_many_through`). A hit prints `<box>  <entry key>  <status>  <title>`; the last line is the
  scope: ranked count, boxes searched, closed included, archived not searched, boxes not searched,
  "more may match". `--json` is one object with `hits` (each with `box`).
- Fallbacks keep the one-box rule (corrected 2026-12-28). A query asked in a linked worktree runs on
  the boxes and the index of the main checkout, its paths are absolute, and a `note:` says where the
  hits come from. When no semantic index answers (a context that cannot open, a query that does not
  run, an index with no vector), the entries of the folder the call was made in are ranked by their
  words (BM25 and authority, at most `--limit`), and a `note:` says why no index answered.
- Dispatch (`cli::boxes::mod`): `is_meaning` accepts the key-less form; `meaning_run` sends the
  key-less form and a multi-collection box to `find_many_by_meaning`. The two refusals disappear;
  `find_over` still refuses `--meaning` for the synchronous path, where nothing can be searched.
- Help: the `find` lines of the box card and `codescout box help find` name the key-less form.

## Costs against the iron law

Adds no surface; removes two refusals (laws 1, 5: one call answers). A global rank hides which box
ranked what only if the box column is dropped, so every hit names its box (law 6, say what you did).

## Left to the builder (marked as calls)

- The `or` has one branch per collection. If a repository has so many that `doc find` refuses the
  filter, the answer must say so and not truncate: the refusal of `doc` is passed on as the "did not
  run" fallback.
