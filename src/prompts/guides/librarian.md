<!-- @seg librarian-guide-intro -->
# Librarian & Artifact Guide

Artifacts are Markdown files indexed by each checkout's derived index. Use `get_guide("box")`
for box workflows and citation syntax.

---

<!-- @seg artifact-model -->
## Artifact Model
<!-- serves: doc.get, doc.create -->
<!-- requires: docs/trackers/ — Backing Store, Not a Docs Folder -->

Every artifact is a markdown file with YAML frontmatter: `id`, `kind` (`spec`, `plan`,
`adr`, `tracker` or any custom value), `status`, `title`, `owners`, `tags`, `topic`. The file
is the source of truth and the derived index is rebuilt from it; a link or an event is a line or
a section of the file.

<!-- @seg artifact-model-name-by-key -->
- Name a document by its `key` (or `[[key]]`); a 16-hex id is refused. Responses give `key` and
  `rel_path`. A file whose name gives no key, or whose key another file holds, has no name until
  you rename it.
<!-- @seg artifact-model-create-find-first -->
- `create` needs `kind`, `title` and `rel_path`, and the file must not exist: `find` first,
  so you do not make a duplicate.
<!-- @seg artifact-model-rel-path-move -->
- `rel_path` is not a frontmatter field and `update` cannot change it: use `move`.

---

<!-- @seg trackers-backing-store -->
## docs/trackers/ — Backing Store, Not a Docs Folder

`docs/trackers/` is the librarian's backing store. **Do not `read_file` a tracker there:**
a raw read returns the whole file where `doc(get)` returns one section. Find it with
`doc(action="find", semantic="…")`, then read it with `doc(action="get", id=…, full=true)` or
one section with `heading="## Foo"`. A box collection (`docs/boxes/<box>/<collection>/`) is read with
`codescout box <box>/<collection>` (its rules) and `codescout box <box>/<collection> show <entry>`.

---

<!-- @seg filter-syntax-ast -->
## Filter Syntax
<!-- serves: doc.find -->

`filter` is the schema's MongoDB-style AST, e.g.
`{"and": [{"kind": {"eq": "tracker"}}, {"rel_path": {"prefix": "docs/trackers"}}]}`. Where
codescout differs:

<!-- @seg filter-syntax-kind-status-params -->
- The top-level `kind` and `status` parameters are `eq` leaves ANDed with `filter`.
<!-- @seg filter-syntax-tags-owners-scalars -->
- On `tags` and `owners`, `contains` and `in` test membership. On a scalar column `contains`
  is `LIKE '%v%'`; `prefix` is `LIKE 'v%'`.
<!-- @seg filter-syntax-rel-path -->
- `rel_path` is anchored at a `/` boundary: `eq` is the file, `prefix` the directory,
  `contains` anywhere in the path.
<!-- @seg filter-syntax-times -->
- Times are ms-epoch integers, not ISO-8601.
<!-- @seg filter-syntax-scope -->
- `scope`: `project` (default) is the active project, `repo` its git repository, `umbrella`
  the `[[umbrella]]` of `workspace.toml` that holds it. `all` means `umbrella` when there is
  one and is an error otherwise.
<!-- @seg filter-syntax-semantic-fallback -->
- `semantic=` needs an embedder configured at server start; without one it falls back to a
  LIKE match on `title` and `topic`.

<!-- @seg filter-syntax-entry-grain -->
**Entry grain.** `doc(action="get", entry_filter=…)` applies the same AST in memory to one
document's entries. There `contains` ignores case, and a field no entry has is not an error
but a `filter_warnings.unknown_fields` list, so an empty result can be a misspelt field.

---

<!-- @seg tracker-workflow-intro -->
## Tracker Workflow

A tracker is an artifact with `kind: tracker`. A tracker that is a box collection is worked with
`codescout box <box>/<collection>`; what follows applies to every tracker.

<!-- @seg tracker-repeating-rows-in-box -->
### Repeating rows live in a box
<!-- serves: doc.append_entry -->

A tracker with repeating rows keeps its records in a box, not in augmentation params:
codescout does not write params. Record a row with `codescout box <box> add`. A ledger
that still holds params is moved into a box with `codescout trackers` (the
`migrating-trackers` skill). `append_entry` with `entry_collection`, `update_entry`,
`doc(action="augment")`, and `doc(action="update")` or `doc(action="create")` carrying `params` or
`entry_collection` are refused before any write.

<!-- @seg tracker-table-needs-entry-headings -->
A table in the committed markdown is hand-written. `link_scan` binds a `PREFIX-N` citation only to a
`## <ID> — <title>` heading, so an entry that lives only in a table row cannot be cited:
give each entry a heading.

<!-- @seg augmentation-lifecycle -->
## Augmentation Lifecycle
<!-- serves: doc.augment -->

An augmentation attaches a persistent prompt to an artifact. It is the sidecar file the
document declares with `expects_augmentation:`, and `doc(action="augment")` is refused with the
line that names that file: write it yourself and commit it: codescout reads the committed sidecar only, so `get` and `update`
do not see an uncommitted one.

<!-- @seg tracker-change-one-entry-in-box -->
### Changing ONE entry: in the box
<!-- serves: doc.update_entry -->

Codescout does not change one entry of a params ledger: `update_entry` is refused. Records
live in a box; change one there.

<!-- @seg tracker-rekey-prefix -->
To move a whole `PREFIX-N` namespace, `doc(action="rekey_prefix", id=…, from="T", to="SRI")`
rewrites the ledger's file (the defining headings, the in-body citations, `entry_prefix` and the
`entry_high_water_<PREFIX>` mark) and the sidecar the ledger declares (the `params_schema` id
pattern and the `prompt`). It is a dry run until `force=true`. It refuses while another document
cites an entry of the old prefix (`[[key:T-3]]`), naming that document: repoint that text first.

---

<!-- @seg body-editing-surfaces -->
## Body Editing Surfaces

Write a tracker's body with `patch={body_edits: […]}`, the default for tracker maintenance, or
with `patch={body: "…"}` for a first body or a deliberate rewrite. `edit_file` refuses a ledger
(a document that declares an `entry_prefix`) on every path (heading grammar, `edits[]`,
`insert`, `old_string`/`new_string`, `replace_all`) and points back at `doc(action="update")`;
any other document is edited directly.

<!-- @seg body-edit-anti-pattern-section-writeback -->
### Choosing a mode — anti-patterns
<!-- serves: doc.update -->

**Avoid this anti-pattern:** reading one section with `doc(action="get", heading=…)` and writing it back
as `patch={body: <that section>}`. The body becomes that one section. Write the section
instead:

```text
doc(action="update", id=X, patch={body_edits: [{heading: "Currently Shipped",
    action: "insert_after", at: "after-heading-line", content: "..."}]})
```

<!-- @seg body-edit-no-replace-parent -->
**Do not `replace` a parent to add a child.** `replace` always consumes the section's
subsections; `include_subsections: true` only permits it. Rebuilding `## Wins` from memory
to add `### W-3` drops every child you forgot, and the shrink guard cannot see that when the
write grows the file. The response lists what it consumed in `replaced_subsections`: read it
(afterwards, § *doc — Event Log*). To add a sibling, `insert_after` the last existing child.

<!-- @seg body-edit-shrink-guard -->
### The shrink guard, `force`, and `patch`'s accepted keys
<!-- serves: doc.update -->

The guard exempts files under 200 B and `append_mode` + `history_cap` artifacts, whose
trimming is meant to shrink them. Otherwise a body write that loses more than half the bytes
or lines is refused, naming which, until you pass `force=true`. `patch` takes only the keys
the schema lists; an unknown key is refused with the valid ones.

<!-- @seg librarian-actions-opt-in-refusals -->
## librarian(action=...) — Reference
<!-- serves: librarian.reindex, librarian.link_scan, librarian.doctor, librarian.audit_doc_refs, librarian.context, librarian.tracker_design, librarian.legibility_scan -->

A derived-index checkout commits `/.codescout/derived.db*` in its root `.gitignore`.
On a checkout that has not, `find`, `get`, `state_at`, `graph`, `event_list`,
`context`, `link_scan`, `workspace_state_at` and `audit_doc_refs`
at `project` scope are refused with that line to commit (no repository: `git init` hint);
`tracker_design` is refused when it lists. With no project they are refused at every scope, and
so is `doctor`. `doctor` and `status` report the state of a checkout that has not opted in, and
`reindex` refuses when no target has opted in.
At `umbrella` and `all` scope `find`, `context` and `workspace_state_at` read the opted-in members, name the others in `hints.not_opted_in`, and refuse when none has opted in (`context` `all`: own, umbrella, roots).

<!-- @seg librarian-actions-table -->
| Action | What it does |
|--------|-------------|
| `context` | A bundle around a `topic`, or the link-graph neighbourhood of `anchor_id`; call it before artifact work. An augmented artifact arrives under a `<!-- [LIVE] -->` header with its prompt as a blockquote: a standing instruction. |
| `reindex` | Embeds a checkout's derived index (`reembed=true`: every chunk again). |
| `link_scan` | Reports the citations that do not resolve (dangling, ambiguous, cross-repo), `malformed` and `legacy_forms`, with edge counts by kind. On a derived-index checkout every edge is derived from the files, so `write=true` is refused. |
| `tracker_design` | Archetypes for a new tracker; call it before you create one. |
| `workspace_state_at` | Every artifact as of a commit or timestamp. |
| `audit_doc_refs` | Lints markdown for stale code refs (paths, symbols, links, line refs); writes no tracker. |
| `legibility_scan` | Ranks refactor candidates from tool-call friction and the symbol index. `write=true` is refused. |
| `doctor` | Read-only checks over each checkout's derived index: keys, augmentation sidecars, statement validity, bug records. |

<!-- @seg doctor-report-scope -->
### doctor — the report's scope
<!-- serves: librarian.doctor -->

The report is project-scoped; a foreign finding appears only when a local document
cites it. File checks read each scope checkout (`project` adds a worktree's main checkout, `repo`
every checkout, `umbrella` every member) from its own derived index; no other checkout is read.
`summary.served` names each checkout's source (`derived`,
`not_opted_in`, `pending`, `failed`); `pending` and `failed` are checked by nothing: no row of
their checkout is read. A `not_opted_in` checkout gets no check, and
`summary.not_opted_in_remedy` names the line to commit. Rows
name documents by `key`, relative `path` (+ `checkout`). The key checks `duplicate_key` (one row
per holder: `by_check` counts holders) and `invalid_key` judge a checkout's keys whole, not by
project; the augmentation checks `augmentation_declaration_unparseable`,
`augmentation_declared_but_absent` and `sidecar_unparseable` are project-scoped like the rest.
All five run per `derived` checkout and are `by_check` keys
once they ran on at least one checkout; `summary.not_run` lists the `pending` and `failed`
checkouts, not `not_opted_in`, under these checks.

<!-- @seg event-log-intents -->
## doc — Event Log
<!-- serves: doc.event_create, doc.event_list -->

Events are immutable and anchored to git commits. Before non-trivial work on an artifact
(a revision, a supersession, a status flip) record an `intent`; when it ends, a `verdict`
whose `resolves_intent_event_id` names it (`confirmed`, `refuted`, `partial` or
`abandoned`). A `reviewed` event says the artifact still matches reality. Skip `intent` for
a mechanical edit no future reader would ask about.

<!-- @seg event-log-text-twin-documents -->
A document that is not a ledger or a collection index keeps its `note`, `verdict`, `intent`,
`reviewed` and `external_signal` events as text: one `### <kind> — <UTC time> — <author>` section
each under a closing `## Events` heading. The event is that section: no row is written,
`text_twin` is `written`, and the default parent is the document's newest event. A ledger (it
declares `entry_prefix` or an augmentation, or it is a `kind: tracker` document with two or more
`## F-3 — …` entry headings), a collection index (`kind: collection`) and a document whose
frontmatter does not parse are refused: no event is recorded, and the refusal says where to record
it instead. So is a document that code or a harness reads by content (a file under a dot
directory, a page of an mdBook, a root `CLAUDE.md` or `AGENTS.md`, a file named by `include_str!`
in a Git-tracked Rust source), a ledger under a dot directory included, and so is a kind with no
text: `status_change` and `field_patch` (use `doc(action="update")`) and `superseded_by` (use
`doc(action="link", rel="supersedes", src_id=<newer doc>, dst_id=<this doc>)`; a lifecycle entry takes no
superseding link: set its status with `doc(action="update")` and cite the successor in its body). Any other
document takes the text, whether or not it carries `single_writer`. A verdict's
`resolves_intent_event_id` names an `intent` of the same document, resolved once.
`event_create` resolves the `id` and each `also_mutates` item over the checkout's own derived
index and writes its own files: from a linked worktree a document the
worktree has no file for is refused, by its key or by the main checkout's id,
and a worktree copy that is a ledger refuses a note although the main checkout's file is plain.

<!-- @seg event-log-body-forensics -->
Body forensics: a body write records no event; the file and git are the record.

---

<!-- @seg graph-relationship-map -->
## doc(action="graph") — Relationship Map
<!-- serves: doc.graph, doc.link -->

`doc(action="graph", id=…, depth=2, rels=[…])`: Returns BFS traversal of linked artifacts up to `depth`.

<!-- @seg graph-link-writes-relations-line -->
`doc(action="link")` also writes the line `**<Label>:** [[key]]` under a closing
`## Relations` heading of the source document, the label being the rel in sentence case
(`depends_on` gives `Depends on`). The link is that line in the file, an edge of the checkout's
derived index once indexed. The result names the file by `key` and
`rel_path`, and a skipped line returns `text_twin: "skipped: <reason>"`.
The same link twice leaves one line. A link whose source is a ledger or a
collection index is refused with the reason, since a line there names no one subject. A link
whose rel gives no label or whose destination has no key to cite is refused too. A link to a
ledger is written. Both ends resolve over the checkout's own derived index, as an event's do.

---

<!-- @seg opted-in-checkout-resolution -->
## Opted-in checkout

A checkout opts in by committing `/.codescout/derived.db*` in its root `.gitignore`. There
`update` and `delete` resolve `id` as a key over the derived index and edit the file in the
session's own checkout; from a linked worktree that is the worktree's file.
`update` and `delete` write the file only. `augment` resolves `id`
the same way and is refused with the line that names the sidecar file, in a linked worktree too.
`append_entry` resolves `id` the same way and allocates from the ledger's file, so two
worktrees can issue one id: the merge of their branches shows it, as a conflict at one anchor
or as `entry_defined_twice` at two. `create`, `update`, `move`, `delete`, `augment`,
`append_entry`, `event_create`, `link` and `rekey_prefix` in a checkout that has not opted in
are refused, with the line to commit;
so is a 16-hex id in any field (an `id`, a link end, an event target, a cite): name the
document by its key (a cite by its key, `<key>:<TOKEN>` or path); a file the key space keeps out
has no key. A `create` writes the session's own
checkout.
`update` checks an entry-prefix claim against the documents of the checkout, in a worktree too.

<!-- @seg opted-in-checkout-box-writes-from-worktree -->
Box writes run from a linked worktree of an opted-in checkout too, in its own folder, whatever
the box's `commit` mode, but not `add` or `edit` with `--attach --hidden` or a `promote` of an
entry with local files. An unbatched `commit: new-entries` add commits on the worktree's
branch. A `commit: batched` box records in that worktree's own state folder
(`.codescout/box/state/batched/`), and a flush there commits on the worktree's branch. A
pending entry is not in that branch until the flush: run `codescout box flush` before you merge
that branch. Only `codescout box` records: the MCP `memory` tool writes the entry file and
commits nothing.

<!-- @seg archiving-moving-trackers -->
## Archiving / Moving Trackers
<!-- serves: doc.move, doc.delete -->

Relocate or archive with `doc(action="move", id=<key>, new_rel_path=…)`, never a bare `git mv`.
`move` renames the file, changes no byte of it except its own `[[old-key]]` and
`[[old-key:TOKEN]]` citations. A move that changes the key rewrites the
`[[old-key]]` and `[[old-key:TOKEN]]` citations of the checkout's documents, the moved file
included (`key_citations_rewritten`).
A bare `git mv` rewrites no citation. `move` needs a checkout that has opted in, and
refuses an existing destination.

<!-- @seg move-stage-both-halves -->
**Stage both halves: `git add -- <old> <new>`; confirm both lettered in column 1 of `git
status --short` — one `R`, or `D`+`A`. Never `R` alone: a *similarity*
verdict straddling git's 50% cutoff either way, present when stale.**

<!-- @seg move-consequence-stage-rewritten-files -->
Two consequences:

- Stage the files the rewrite edited (`stage_also`) in the same commit, and re-point prose
  that cites the old path: `inbound_path_citations` lists up to 20,
  `inbound_path_citation_count` gives the total.
<!-- @seg move-consequence-key-changed -->
- Do not cache a key across a move that changes it (`key_changed`): the old key stops
  resolving at once.

<!-- @seg delete-needs-opted-in-checkout -->
`doc(action="delete", id=…)` needs a checkout that has opted in and names a document of it by its
key. When the file is already gone it answers that nothing is left to delete. Prefer `move`: a
delete of a file git never held destroys its only copy.

<!-- @seg common-mistakes-table -->
## Common Mistakes

| Mistake | Fix |
|---------|-----|
| `librarian(action="find")` | `doc(action="find")`: `doc` acts on documents, `librarian` on the whole workspace |
| `doc(...)` without `action` | Every `doc` call names its `action` |
| `filter={"eq":{"field":"kind","value":"tracker"}}` | `filter={"kind":{"eq":"tracker"}}`: a leaf is `{field:{op:value}}` |
| `read_file` or `git mv` on a tracker | `doc(action="get")`, `doc(action="move")` |
