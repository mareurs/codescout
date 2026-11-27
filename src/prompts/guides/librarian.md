# Librarian & Artifact Guide

Artifacts are markdown files the librarian catalog indexes. This guide states what the
`doc` and `librarian` schemas do not. Boxes and the citation grammar are in
get_guide("tracker-conventions").

---

## Artifact Model
<!-- serves: doc.get, doc.create -->
<!-- requires: docs/trackers/ — Backing Store, Not a Docs Folder -->

Every artifact is a markdown file with YAML frontmatter: `id`, `kind` (`spec`, `plan`,
`adr`, `tracker` or any custom value), `status`, `title`, `owners`, `tags`, `topic`. The file
is the source of truth and the catalog an index rebuilt from it, except for what only the
catalog holds: links, events and augmentation params.

- Name a document by its `key` (or `[[key]]`). Responses give `key` and `rel_path`, and the
  16-hex `id` only where no key names the document. `id` derives from the absolute path, so a
  file at another path has another one.
- `create` needs `kind`, `title` and `rel_path`, and the file must not exist: `find` first,
  so you do not make a duplicate.
- `rel_path` is not a frontmatter field and `update` cannot change it: use `move`.

---

## docs/trackers/ — Backing Store, Not a Docs Folder

`docs/trackers/` is the librarian's backing store. **Do not `read_file` a tracker there:**
the raw file lacks what only the catalog holds (links, augmentation, events). Find it with
`doc(action="find", semantic="…")`, then read it with `doc(action="get", id=…, full=true)` or
one section with `heading="## Foo"`. A box collection (`docs/boxes/<box>/<collection>/`) is read with
`codescout box <box>/<collection>` (its rules) and `codescout box <box>/<collection> show <entry>`.

---

## Filter Syntax
<!-- serves: doc.find -->

`filter` is the schema's MongoDB-style AST, e.g.
`{"and": [{"kind": {"eq": "tracker"}}, {"rel_path": {"prefix": "docs/trackers"}}]}`. Where
codescout differs:

- The top-level `kind` and `status` parameters are `eq` leaves ANDed with `filter`.
- On `tags` and `owners`, `contains` and `in` test membership. On a scalar column `contains`
  is `LIKE '%v%'`; `prefix` is `LIKE 'v%'`.
- `rel_path` is anchored at a `/` boundary: `eq` is the file, `prefix` the directory,
  `contains` anywhere in the path.
- Times are ms-epoch integers, not ISO-8601.
- `scope`: `project` (default) is the active project, `repo` its git repository, `umbrella`
  the `[[umbrella]]` of `workspace.toml` that holds it. `all` means `umbrella` when there is
  one and is an error otherwise.
- `semantic=` needs an embedder configured at server start; without one it falls back to a
  LIKE match on `title` and `topic`.

**Entry grain.** `doc(action="get", entry_filter=…)` applies the same AST in memory to one
document's entries. There `contains` ignores case, and a field no entry has is not an error
but a `filter_warnings.unknown_fields` list, so an empty result can be a misspelt field.

---

## Tracker Workflow

A tracker is an artifact with `kind: tracker`. A tracker that is a box collection is worked with
`codescout box <box>/<collection>`; what follows applies to every tracker.

### Repeating rows live in a box
<!-- serves: doc.append_entry -->

A tracker with repeating rows keeps its records in a box, not in augmentation params:
codescout does not write params. Record a row with `codescout box <box> add`. A ledger
that still holds params is moved into a box with `codescout trackers` (the
`migrating-trackers` skill). `append_entry` with `entry_collection`, `update_entry`, and
`doc(action="augment")`, `doc(action="update")` or `doc(action="create")` carrying `params` or
`entry_collection` are refused before any write.

A table in the committed markdown is hand-written. `link_scan` binds a `PREFIX-N` citation only to a
`## <ID> — <title>` heading, so an entry that lives only in a table row cannot be cited:
give each entry a heading.

## Augmentation Lifecycle
<!-- serves: doc.augment, doc.gather, doc.list_stale -->

Augmentation attaches a persistent prompt to any artifact. `merge=false` (the default)
replaces the augmentation fields and resets those you omit. `merge=true` overlays the sibling
fields you pass (prompt, `params_schema`, `render_template`). `params`, `params_path` and
`entry_collection` are refused: params are not written.

Which parts persist where, and which travel to another machine:
get_guide("librarian-runtime") § *Where catalog state lives*.

### Changing ONE entry: in the box
<!-- serves: doc.update_entry -->

Codescout does not change one entry of a params ledger: `update_entry` is refused. Records
live in a box; change one there.

To move a whole `PREFIX-N` namespace, `doc(action="rekey_prefix", id=…, from="T", to="SRI")`
rewrites the ledger's file (the defining headings, the in-body citations, `entry_prefix` and the
`entry_high_water_<PREFIX>` mark) and the sidecar the ledger declares (the `params_schema` id
pattern and the `prompt`). It is a dry run until `force=true`. It refuses while another document
cites an entry of the old prefix (`[[key:T-3]]`), naming that document: repoint that text first.

### Refreshing an augmented artifact — the cycle and the stale check
<!-- serves: doc.list_stale -->

**Refresh cycle** (run by the agent, not automatic): `doc(action="gather", id=…)` collects
context and writes nothing; you write the new body; then
`doc(action="update", id=…, patch={body: "…"}, commit_refresh=true)` writes it and records
the refresh in one call. `doc(action="list_stale", threshold_hours=24)` lists what is due.

---

## Body Editing Surfaces

Write a tracker's body with `patch={body_edits: […]}`, the default for tracker maintenance, or
with `patch={body: "…"}` for a first body or a deliberate rewrite. `edit_file` refuses a ledger
(a document that declares an `entry_prefix`) on every path (heading grammar, `edits[]`,
`insert`, `old_string`/`new_string`, `replace_all`) and points back at `doc(action="update")`;
any other document is edited directly.

### Choosing a mode — anti-patterns
<!-- serves: doc.update -->

**Avoid this anti-pattern:** reading one section with `doc(action="get", heading=…)` and writing it back
as `patch={body: <that section>}`. The body becomes that one section. Write the section
instead:

```text
doc(action="update", id=X, patch={body_edits: [{heading: "Currently Shipped",
    action: "insert_after", at: "after-heading-line", content: "..."}]})
```

**Do not `replace` a parent to add a child.** `replace` always consumes the section's
subsections; `include_subsections: true` only permits it. Rebuilding `## Wins` from memory
to add `### W-3` drops every child you forgot, and the shrink guard cannot see that when the
write grows the file. The response lists what it consumed in `replaced_subsections`: read it
(afterwards, § *doc — Event Log*). To add a sibling, `insert_after` the last existing child.

### The shrink guard, `force`, and `patch`'s accepted keys
<!-- serves: doc.update -->

The guard exempts files under 200 B and `append_mode` + `history_cap` artifacts, whose
trimming is meant to shrink them. Otherwise a body write that loses more than half the bytes
or lines is refused, naming which, until you pass `force=true`. `patch` takes only the keys
the schema lists; an unknown key is refused with the valid ones.

## librarian(action=...) — Reference
<!-- serves: librarian.reindex, librarian.link_scan, librarian.doctor, librarian.audit_doc_refs, librarian.context, librarian.tracker_design, librarian.legibility_scan, librarian.audit_log -->

A derived-index checkout commits `/.codescout/derived.db*` in its root `.gitignore`.

| Action | What it does |
|--------|-------------|
| `context` | A bundle around a `topic`, or the link-graph neighbourhood of `anchor_id`; call it before artifact work. An augmented artifact arrives under a `<!-- [LIVE] -->` header with its prompt as a blockquote: a standing instruction. |
| `reindex` | Re-scans and classifies markdown. Nothing watches files, so run it after files change outside `doc`, and at session start on a busy workspace. |
| `link_scan` | Reports prose citations (dangling, ambiguous, cross-repo); `write=true` writes and prunes `cites` edges. On a derived-index checkout it reports edges by kind, `malformed` and `legacy_forms`, and refuses `write=true`. |
| `tracker_design` | Archetypes for a new tracker; call it before you create one. |
| `workspace_state_at` | Every artifact as of a commit or timestamp. |
| `audit_doc_refs` | Lints markdown for stale code refs (paths, symbols, links, line refs) into an `audit_issues` tracker; run it before a doc-heavy merge. |
| `legibility_scan` | Ranks refactor candidates from tool-call friction and the symbol index into the `legibility-backlog` tracker, closing the refactored ones. |
| `doctor` | Read-only checks: catalog drift, statement validity, bug records, augmentation drift and, on a derived-index checkout, keys. `fix=` repairs. |
| `merge_worktree` | Folds a worktree session's shadow rows onto main. See § Worktree overlay below. |
| `audit_log` | Who changed which catalog row, and when (`unknown` is an unidentified writer). It also reads other hosts' committed shards in `.codescout/audit/`; `export=true` writes this host's shard, which you commit. |

### doctor repairs — what each `fix=` mode does
<!-- serves: librarian.doctor -->

What the `fix` schema does not say:

- `reseat_worktree` takes the report's `scope`. It skips a row whose worktree is still
  registered (the row carries `"registered": true`): run `merge_worktree` for those.
  Collisions are reported and left as they are.
- `repair_frontmatter_id` stamps no id into a file that has none, because that would put
  the file under the librarian guard.
- `mint_slugs` is the one mode `scope` and `root` do not narrow. It writes only
  machine-local catalog rows, so its dry run names other repositories' artifacts. A slug
  cannot change once minted.
- `export_augmentations` exports only the rows this catalog holds: run it on the machine
  that has them.

The report is project-scoped too; a foreign finding appears only when a local artifact
cites it. On a derived-index checkout, file checks read each scope checkout (`project` adds a
worktree's main checkout, `repo` every checkout, `umbrella` every member) from its own store;
catalog-row checks read old rows. `summary.served` names each checkout's source (`derived`,
`old_catalog`, `pending`, `failed`); all but `derived` are checked on the old catalog. Rows
name documents by `key`, relative `path` (+ `checkout`). `duplicate_key` (one row per holder:
`by_check` counts holders) and `invalid_key` run per `derived` checkout and are `by_check` keys
once they ran on at least one checkout; `summary.not_run` lists the `pending` and `failed`
checkouts, not `old_catalog`, under the key checks, and a checkout whose rows are not kept under
the catalog-row checks.

## doc — Event Log
<!-- serves: doc.event_create, doc.event_list -->

Events are immutable and anchored to git commits. Before non-trivial work on an artifact
(a revision, a supersession, a status flip) record an `intent`; when it ends, a `verdict`
whose `resolves_intent_event_id` names it (`confirmed`, `refuted`, `partial` or
`abandoned`). A `reviewed` event says the artifact still matches reality. Skip `intent` for
a mechanical edit no future reader would ask about.

A document that is not a ledger or a collection index also keeps its `note`, `verdict`,
`intent`, `reviewed` and `external_signal` events as text: one
`### <kind> — <UTC time> — <author>` section each under a closing `## Events` heading. The
text is written before the row, `text_twin` reports `written` or `skipped: <reason>`, and a
failed text write records no row. A ledger (it declares `entry_prefix` or an augmentation, or it is
a `kind: tracker` document with two or more `## F-3 — …` entry headings), a collection
index (`kind: collection`) and a document whose frontmatter does not parse are refused: no event
is recorded, and the refusal says where to record it instead. A document that code or a harness
reads by content (a file under a dot directory, a page of an mdBook, a root `CLAUDE.md` or
`AGENTS.md`, a file that an `include_str!` names) keeps the row only, with the skip in
`text_twin`, even when it is a ledger (a ledger under a dot directory is skipped, not refused).
Any other document takes the text, whether or not it carries `single_writer`.
`event_create` resolves the `id`, each `also_mutates` item and a `superseded_by` target over the
checkout's own derived index and writes its own files: from a linked worktree a document the
worktree has no file for is refused, by its key or by the main checkout's id, and nothing forks,
and a worktree copy that is a ledger refuses a note although the main checkout's file is plain.

Body forensics: a body write records no event; the file and git are the record.

---

## doc(action="graph") — Relationship Map
<!-- serves: doc.graph, doc.link -->

`doc(action="graph", id=…, depth=2, rels=[…])`: Returns BFS traversal of linked artifacts up to `depth`.

`doc(action="link")` also writes the line `**<Label>:** [[key]]` under a closing
`## Relations` heading of the source document, the label being the rel in sentence case
(`depends_on` gives `Depends on`). The line is written before the row; the result names the
file by `key` and `rel_path`, and a skipped line returns `text_twin: "skipped: <reason>"`.
The same link twice leaves one line and one row. A link whose source is a ledger or a
collection index is refused with the reason, since a line there names no one subject. A link
whose rel gives no label or whose destination has no key to cite is refused too. A link to a
ledger is written. Both ends resolve over the checkout's own derived index, as an event's do.

---

## Worktree overlay
<!-- serves: librarian.merge_worktree -->

A session in a linked git worktree reads the main checkout's catalog through an overlay:

- **Reads** see main's artifacts live. Where the worktree holds a shadow of the same
  document, `find` and `get` return the shadow, marked `"overlay": true`.
- **Fork on first write.** The first `event_create` or `link` that names a document the main
  checkout holds a row for copies that row to a shadow row at the worktree
  path, with its fork-time base; later writes land on the shadow. A document the main checkout
  holds no row for gets a row at the worktree path, with no fork. `augment` from a worktree
  is refused: act from the main checkout. `move` renames the file of the worktree's own
  checkout. `append_entry` allocates the id
  from the worktree's own file of the ledger and forks nothing, unless the call has `cites`:
  that forks the main checkout's row of the ledger for its `entry_cite` rows.
- **Merge** with `librarian(action="merge_worktree", root=<worktree>, dry_run=true)`, then
  without `dry_run`: each shadow's delta against its base is folded onto its main twin,
  worktree-born rows are reseated and the registration closes. `abandon=true` drops the
  shadows instead: an entry held only in params is lost, one in the markdown stays in its file.
- **A renumber conflict** on an id the worktree's source defines by heading is skipped, and
  the registration stays active; the conflict's `source` says which source decided. When the
  worktree's file or branch tip defines the id, `abandon` is the only exit. When main's file
  stood in because the worktree's could not be read, make it readable (or restore the branch
  at its tip) and merge again.

### Opted-in checkout
<!-- serves: librarian.merge_worktree -->

A checkout opts in by committing `/.codescout/derived.db*` in its root `.gitignore`. There
`update` and `delete` resolve `id` as a key over the derived index and edit the file in the
session's own checkout; from a linked worktree that is the worktree's file, and nothing forks.
Their only catalog write keeps an existing row at that path in step. `augment` resolves `id`
the same way and stores the augmentation in the main checkout's row, made on demand.
`append_entry` resolves `id` the same way and allocates from the ledger's file, so two
worktrees can issue one id: the merge of their branches shows it, as a conflict at one anchor
or as `entry_defined_twice` at two. `create`, `update`, `move`, `delete`, `augment`,
`append_entry`, `event_create`, `link` and `rekey_prefix` in a checkout that has not opted in
are refused, with the line to commit;
so is an `id`, a link end, an event target or a 16-hex cite that only the old catalog
holds, which is named by its key or its path instead. A `create` writes the session's own
checkout. A worktree write of an event, a link or a citation (an `append_entry` with `cites`)
forks the main checkout's row of each document it names that has one, makes a row at the
worktree path for one that has none, and `merge_worktree` folds a fork's events, links and
observations onto the main row, then deletes the fork and its `entry_cite` rows, which are not
folded. A worktree refuses `commit_refresh` and an entry-prefix claim, and in the main checkout
`update` applies them only to an existing row. Once every checkout of its umbrellas has opted
in, `reindex` and `create` make no rows (`create` with `augment` does). `delete` of a document
whose file is gone drops its row at that path, and is refused when there is no row there.

Box writes run from a linked worktree of an opted-in checkout too, in its own folder, whatever
the box's `commit` mode, but not `add` or `edit` with `--attach --hidden` or a `promote` of an
entry with local files. An unbatched `commit: new-entries` add commits on the worktree's
branch. A `commit: batched` box records in that worktree's own state folder
(`.codescout/box/state/batched/`), and a flush there commits on the worktree's branch. A
pending entry is not in that branch until the flush: run `codescout box flush` before you merge
that branch. Only `codescout box` records: the MCP `memory` tool writes the entry file and
commits nothing.

## Archiving / Moving Trackers
<!-- serves: doc.move, doc.delete -->

Relocate or archive with `doc(action="move", id=<key>, new_rel_path=…)`, never a bare `git mv`.
`move` renames the file, changes no byte of it except its own `[[old-key]]` and
`[[old-key:TOKEN]]` citations, and writes no catalog row. A move that changes the key rewrites the
`[[old-key]]` and `[[old-key:TOKEN]]` citations of the checkout's documents, the moved file
included (`key_citations_rewritten`).
A bare `git mv` rewrites no citation. `move` needs a checkout that has opted in, and
refuses an existing destination.

**Stage both halves: `git add -- <old> <new>`; confirm both lettered in column 1 of `git
status --short` — one `R`, or `D`+`A`. Never `R` alone: a *similarity*
verdict straddling git's 50% cutoff either way, present when stale.**

Two consequences:

- Stage the files the rewrite edited (`stage_also`) in the same commit, and re-point prose
  that cites the old path: `inbound_path_citations` lists up to 20,
  `inbound_path_citation_count` gives the total.
- Do not cache a key across a move that changes it (`key_changed`): the old key stops
  resolving at once.

`doc(action="delete", id=…)` needs a checkout that has opted in and names a document of it
(a key, or the id of a document the index holds). When the file is already gone it drops only
the row at that path. Prefer `move`: what `delete` removes from the catalog cannot be restored.

## Common Mistakes

| Mistake | Fix |
|---------|-----|
| `librarian(action="find")` | `doc(action="find")`: `doc` acts on documents, `librarian` on the whole catalog |
| `doc(...)` without `action` | Every `doc` call names its `action` |
| `filter={"eq":{"field":"kind","value":"tracker"}}` | `filter={"kind":{"eq":"tracker"}}`: a leaf is `{field:{op:value}}` |
| `read_file` or `git mv` on a tracker | `doc(action="get")`, `doc(action="move")` |

---

## Runtime tips

Scope hints, where the catalog and the vector cache live, gather sources and classifier
overrides: **`get_guide("librarian-runtime")`**.
