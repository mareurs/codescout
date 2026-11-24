# Librarian & Artifact Guide

Artifacts are markdown files indexed by the librarian catalog. This guide
covers the artifact model, filter AST, augmentation lifecycle, event log,
and runtime caveats. For boxes and the citation grammar, see
get_guide("tracker-conventions").

---

## Artifact Model
<!-- serves: doc.get, doc.create -->
<!-- requires: docs/trackers/ — Backing Store, Not a Docs Folder -->

Every artifact is a markdown file with YAML frontmatter stored under the project root.

**Fields (frontmatter):**

| Field | Type | Description |
|-------|------|-------------|
| `id` | string (16-hex) | `move` re-mints it. Input takes a key or `[[key]]`; derived `create`/`get`/`find` give `key` and `rel_path`, `id` only where a key cannot name it |
| `kind` | string | `spec`, `plan`, `adr`, `tracker`, or any custom kind |
| `status` | string | `draft`, `active`, `done`, `archived` — or any custom value |
| `title` | string | Human-readable title |
| `owners` | list | Owner names or handles |
| `tags` | list | Free-form tags for filtering |
| `topic` | string | Semantic topic for `librarian(action="context")` grouping |
| `rel_path` | string | Path relative to repo root |

**Important:** use `key` for stable references (links, events) and `rel_path`
(catalog-only, not in frontmatter) for filesystem lookups.

**Required fields for `action="create"`:**
```
doc(
  action="create",
  kind="...",          ← required
  title="...",         ← required
  rel_path="...",      ← required — e.g. "docs/plans/my-plan.md"
  repo="...",          ← optional — workspace root name; if omitted, derived from the active project
  body="...",          ← markdown body (optional but recommended)
  tags=[...],          ← optional
  owners=[...],        ← optional
  topic="...",         ← optional
)
```
The file at `rel_path` must not exist; `doc(action="find")` first.

---

## docs/trackers/ — Backing Store, Not a Docs Folder

`docs/trackers/` is the librarian's backing store.
**Never `read_file` a flat tracker file there.** The raw file lacks metadata that only the
catalog holds: link graph, augmentation state, event history.

Always enter via the catalog:
```
doc(action="find", semantic="my topic")         ← search
doc(action="get", id="<id>", full=true)         ← full body
doc(action="get", id="<id>", heading="## Foo") ← read one section
```

A box is read with `codescout box <key>` (its rules) and `codescout box <key> show <entry>`;
the other files there are read through `doc(action="get")`.

---

## Filter Syntax
<!-- serves: doc.find -->

Filters are AST nodes. Two shapes:

**Leaf** — `{"field": {"op": value}}`
```json
{"kind": {"eq": "tracker"}}
{"status": {"eq": "active"}}
{"tags": {"in": ["foo", "bar"]}}
{"title": {"contains": "auth"}}
{"rel_path": {"prefix": "docs/trackers"}}
```

**Composite** — `{"and": [...]}`, `{"or": [...]}`, `{"not": {...}}`
```json
{"and": [{"kind": {"eq": "tracker"}}, {"status": {"eq": "active"}}]}
{"or": [{"status": {"eq": "active"}}, {"status": {"eq": "draft"}}]}
```

**Shortcut params** — `kind` and `status` as top-level params expand to `eq` filters
and combine with `filter` via AND:
```
doc(action="find", kind="tracker", status="active")
```
Equivalent to `filter={"and":[{"kind":{"eq":"tracker"}},{"status":{"eq":"active"}}]}`.

**Ops:** `eq`, `ne`, `in`, `nin`, `gt`, `lt`, `gte`, `lte`, `contains`, `prefix`.
- `contains` on strings → `LIKE '%v%'`; on tag/owner arrays → array membership.
- `prefix` → `LIKE 'v%'`.

**`rel_path` values are repo-relative** — `docs/trackers`, never an absolute path. The
catalog stores one absolute path per artifact and anchors `rel_path` filters onto it at a
`/` boundary: `eq` = this file, `prefix` = under this directory, `contains` = anywhere in
the path. Its `gt`/`lt`/`gte`/`lte` are **refused**, not answered — ordering a relative
value against an absolute column compares a string you did not write.

**Scope:**
- `scope="project"` (default) — active project only (artifacts under its path)
- `scope="repo"` — widen to the active project's enclosing git repo
- `scope="umbrella"` — all projects in the umbrella the active project belongs to (requires `[[umbrella]]` in workspace.toml)

**Entry-grain filtering** — `doc(action="get", entry_filter=…)` is the per-row twin of
artifact-grain `filter`. It uses the same AST and ops, but runs in-memory over the array
named by the augmentation's `entry_collection` field instead of querying the SQL catalog.
`contains` is case-insensitive (matches SQL LIKE behaviour). A filter field absent from
every entry yields a `filter_warnings.unknown_fields` list in the response — the in-memory
engine has no field allowlist (unlike the SQL side, which errors on unknown columns), so an
empty result there may be a field-name typo, not a true zero-match. Lifecycle collection readmes
and augmented trackers that declare an `entry_collection` support this; other prose trackers need
retrofit first.

---

## Tracker Workflow

Trackers are artifacts with `kind: tracker`, often augmented to keep a live
view of project state. A tracker that is a box is worked with `codescout box <key>`
(its rules, fields and statuses); the citation grammar is in
get_guide("tracker-conventions"). This guide covers only the artifact-level
mechanics that apply to all kinds.
### Reach for augmentation — don't hand-maintain the table
<!-- serves: doc.append_entry -->

A tracker with repeating structured rows (defect tables, `F-N`/`W-N` logs) is an
**augmented artifact**: attach a `params` array + `render_template` (+ optional
`entry_collection`) once via `doc(action="augment")`, then add rows with
`doc(action="append_entry")`, change one with
`doc(action="update_entry")`, and filter them with
`doc(action="get", entry_filter={…})`. Reach for a raw
`doc(action="augment", merge=true)` params patch only for a deliberate bulk rewrite —
it replaces the collection rather than merging into it. Merge semantics + the full-array rule
are in *Augmentation Lifecycle* below.

**Read the heading literally: it means don't hand-maintain the *rows*, not that a table
appears in the file.** `render_template` projects params into `librarian(action="context")`
only — **nothing writes it to the body on disk.** Any table in the committed markdown is
hand-written, and a table row defines no citable token: `link_scan` binds `PREFIX-N` to a
`## <ID> — <title>` heading and to nothing else, so an entry that lives only in rows can
never be cited. Give each entry a heading; keep the table too if it reads well.
## Augmentation Lifecycle
<!-- serves: doc.augment, doc.gather, doc.list_stale -->

Augmentation attaches a persistent prompt to any artifact.

**Attach or replace prompt:**
```
doc(action="augment", id="...", augment={prompt: "...", params: {...}})
```

**Merge-patch (`merge=true`)** — patch only the fields you provide, preserve the rest:
```
doc(action="augment", id="...", merge=true, augment={params: {key: value}})
```

`merge=true` also overlays any sibling field you pass — `prompt`, `render_template`,
`params_schema`, `append_mode`, `history_cap`, `entry_collection` — and preserves every
field you omit. Use it to change one field (e.g. widen a `params_schema` enum) without
re-sending the rest; `merge=false` replaces all seven (omitted fields reset to None).

**Oversized params (≳9 KB)** — when `params` is too large to pass inline (a big
findings/rows array), don't try to read it back into context to re-emit it: the result
buffer caps inline reads, so it can't round-trip. Two server-side paths read it directly:
- MCP: `doc(action="augment", id="...", merge=true, augment={params_path: "/abs/path.json"})` — reads the
  file server-side; mutually exclusive with `params`.
- CLI: `codescout doc augment <id> --params @<file> [--merge]` (also `--params -` for
  stdin) — same catalog, same validation.
The merge is a JSON Merge Patch (RFC 7396): arrays are replaced whole, so the file must hold the full array under
its key — a bare-array patch under `merge` is a silent no-op.

### Changing ONE entry — don't hand-build the array
<!-- serves: doc.update_entry -->

**A params patch replaces an entry collection; it does not merge into it.** Sending
`{tasks: [one row]}` to flip one row's status deletes every other row, and the catalog is
not in git, so nothing recovers it. Two purpose-built paths exist so you never have to:

```
doc(action="append_entry", id=…, entry_collection="tasks", id_prefix="T",
         entry={...}, title=…, body=…, anchor_heading=…)    # add a row + its section
doc(action="update_entry", id=…, entry_collection="tasks",
         entry_id="T-7", fields={"status": "done"})         # change a row
```

`update_entry` merges `fields` shallowly onto that one entry — a `null` value deletes the
key, every other entry and every unnamed field is untouched — and returns
`changed_fields` plus `entries_total`. An unknown `entry_id` is refused **with the list of
ids that do exist**, never a silent no-op. `id` is rejected as a field: entry ids key
`entry_cite` rows, so re-keying one *here* would strand its citations. Moving a whole
`PREFIX-N` namespace is a different operation and has its own action —
`doc(action="rekey_prefix", id=…, from="T", to="SRI")` moves the params ids, the
`params_schema` pattern, the defining headings, the in-body citations and the `entry_cite`
rows in one transaction, dry-run by default. It does **not** touch citing files outside the
ledger: those are reported, and `librarian(action="link_scan", write=true)` re-derives their edges once their
prose is repointed.

The wholesale replace stays available for a genuine bulk rewrite. It reports
`entries_before` / `entries_after` on every params write, and adds `entries_removed` plus a
`warning` when the collection shrank — so a mistaken replace is visible in the response
that performed it.

### Refreshing an augmented artifact — the cycle and the stale check
<!-- serves: doc.list_stale -->

**Refresh cycle** (run by the agent, not automatic):
1. `doc(action="gather", id="...")` — collects context; does NOT write
2. Synthesize the new body from the gathered context
3. `doc(action="update", id="...", patch={body: "..."}, commit_refresh=true)` — write + record timestamp

**Stale check:**
```
doc(action="list_stale", threshold_hours=24)
```

---



## Body Editing Surfaces

Augmented artifacts (e.g. trackers with `kind=tracker`) store body and params
separately. The body is the canonical narrative; params are the structured
index. **Editing the body has three surfaces, with different blast radius:**

| Surface | Shape | Effect | When to use |
|---|---|---|---|
| `doc(update, patch={body_edits: [...]})` | Surgical, per-section | Each entry mirrors `edit_file`'s heading-grammar batch shape: `{heading, action, content?\|old_string+new_string?, at?, replace_all?, include_subsections?}`. action is one of replace, insert_before, insert_after, remove, edit - `edit` = scoped text swap (old_string/new_string), `replace` = whole-section overwrite (content). Atomic. | **Default choice for tracker maintenance.** Adding a new section, fixing a typo, replacing one section. |
| `doc(update, patch={body: "..."})` | Total overwrite | The new string replaces the entire body. **Gated by the 50% shrink guard** unless `force=true` is passed. | Initial body authoring, intentional full rewrite. |
| `edit_file` (any grammar) | Refused on managed files, **on every write path** | Returns a `librarian_guard` error pointing back at `doc(update)`. Refused on **every** branch — heading grammar, batch `edits[]`, `insert` prepend/append, and single `old_string`/`new_string`. The `.md` gate's `replace_all=true` escape is not a way around it. | Never on augmented artifacts. |

### Choosing a mode — anti-patterns
<!-- serves: doc.update -->

**Avoid this anti-pattern** (it wipes the rest of the body):

```text
1. doc(get, id=X, heading="Currently Shipped")  → returns one section
2. doc(update, id=X, patch={body: <just that section>})  → WIPES rest of body
```

The fix:

```text
doc(update, id=X, patch={body_edits: [{
    heading: "Currently Shipped",
    action: "insert_after",
    at: "after-heading-line",
    content: "..."
}]})
```

**Second anti-pattern:** `replace` + `include_subsections: true` to add a
sibling entry. `replace` always consumes its section's children; the flag
only decides whether that's refused or permitted — reconstructing a section
from memory to append one entry silently drops any child you forgot:

```text
doc(update, id=X, patch={body_edits: [{
    heading: "## Wins", action: "replace", include_subsections: true,
    content: "## Wins\n\n### W-3 — new\n..."     # W-1, W-2 are GONE
}]})
```

The shrink guard cannot catch this: it compares whole-file totals, so a write that
adds more than it removed passes. The response names the casualties in
`replaced_subsections` — **read it.** (After the fact, § *doc — Event
Log*.) To add a sibling, target the last existing child with `insert_after` instead
of replacing the parent.

### The shrink guard, `force`, and `patch`'s accepted keys
<!-- serves: doc.update -->

**Body-shrink guard.** A body write losing >50% of the file's **bytes or
lines** is refused with `RecoverableError("body-shrink guard: ...")`, naming
which. The hint names `body_edits[]` and the `force=true` escape. Exempt:
files under 200 B, and `append_mode + history_cap` artifacts, whose history
trimming is meant to shrink.

**`patch` accepts only declared keys.** An unknown key returns
`RecoverableError` listing the valid fields.
Accepted keys: `status, title, owners, tags, topic, time_scope, extra, body, body_edits, params`. `extra` is a map of custom frontmatter keys (YAML-only — round-trip-safe, surfaced by `get`, but NOT catalog-indexed / not filterable via `find`; a `null` value deletes a key).

## librarian(action=...) — Reference
<!-- serves: librarian.reindex, librarian.link_scan, librarian.doctor, librarian.audit_doc_refs, librarian.context, librarian.tracker_design, librarian.legibility_scan, librarian.audit_log -->

| Action | What it does |
|--------|-------------|
| `context` | Packs a semantic bundle around a `topic` or `anchor_id`; call it before any artifact task. |
| `reindex` | Re-scan and classify the project's markdown; run after bulk moves or renames. |
| `link_scan` | Report prose citations (dangling, ambiguous, cross-repo); `write=true` materialises and prunes `rel="cites"` edges. On a derived-index checkout (root `.gitignore` commits `/.codescout/derived.db*`) it reports edges by kind, `malformed` and `legacy_forms`, and refuses `write=true`. |
| `tracker_design` | Teaching prompt + archetypes; call BEFORE creating a tracker. |
| `workspace_state_at` | Snapshot of all artifacts at a commit or timestamp. |
| `audit_doc_refs` | Lint markdown for stale code refs (paths, symbols, link targets, line refs). Manual — run before doc-heavy merges. Emits an `audit_issues` tracker. On a derived-index checkout a 16-hex id is Low `legacy_id`; one a non-empty catalog lacks stays High `artifact_missing`. |
| `legibility_scan` | Rank legibility refactor candidates from usage.db friction + the symbol index. Writes the `legibility-backlog` tracker, auto-closing refactored ones. `write=false` for dry-run. |
| `doctor` | Read-only checks — catalog drift (path form, ADS colons, `..` segments, missing files), statement validity (stale/undefined/duplicate entries), bug records (`claim_liveness`), augmentation (declared-but-absent, sidecar/params drift) and, on a derived-index checkout, keys. Per-check JSON report. |
| `merge_worktree` | Fold a worktree session's shadow rows onto their main twins (delta-only) and close the registration. See § Worktree overlay below. |
| `audit_log` | Query the catalog audit trail — who mutated what, when; actor 'unknown' = an unidentified writer. Also merges other hosts' committed shards (`.codescout/audit/*.jsonl`). `export=true` writes this host's shard; commit it. `prune_before_ms`+`confirm` prunes (dry-run by default; excludes `export`). |

**context params:**
```
librarian(action="context", topic="auth middleware")  ← semantic search
librarian(action="context", anchor_id="<id>", max_tokens=N)  ← link-graph neighbourhood
```

### doctor repairs — what each `fix=` mode does
<!-- serves: librarian.doctor -->

Every mode WRITES and is a **dry run until `confirm=true`**. Every mode but `mint_slugs` is scoped (`root=` or the
active project); its row says why. The
report these repair is project-scoped by default too; a foreign finding
surfaces only when a local artifact cites it (umbrella siblings only).

On a derived-index checkout, file checks read each scope checkout (`project` adds a worktree's
main checkout, `repo` every checkout, `umbrella` every member) from its own store; catalog-row
checks read old rows (`not_run` if unkept). `summary.served` names each checkout's source
(`derived`, `old_catalog`, `pending`, `failed`); all but `derived` are checked on the old catalog.
Rows name documents by `key`, relative `path` (+ `checkout`). `duplicate_key` (one row per
holder: `by_check` counts holders) and `invalid_key` run per `derived` checkout and are `by_check`
keys once they ran on at least one checkout; `summary.not_run` lists the `pending` and `failed`
checkouts, not `old_catalog`.

| `fix=` | what it does |
|---|---|
| `prune_missing` | Drops `artifact` + `commits` rows under a dead/renamed root. |
| `reseat_worktree` | Reseats no-collision worktree-scoped catalog rows to their main-repo path. Takes the same `scope` as the report. Collisions are **reported, not reseated** — resolve those with `doc(action="graft")`. A dry run lists candidates under `would_reseat`; `confirm=true` applies and lists them under `reseated`. |
| `rehome` | Migrates a moved repo's rows from `old_root` to `new_root`, preserving ids and history. |
| `repair_frontmatter_id` | Rewrites every `frontmatter_id_mismatch` file's `id:` to its catalog row's id, for every artifact under one root. A file with **no** frontmatter id is left alone rather than stamped, which would subject it to the librarian guard. |
| `mint_slugs` | Backfills `artifact.slug` where NULL. **Corpus-wide — the one mode `scope` and `root` do not narrow**: it writes only machine-local catalog rows, never files. Expect its dry run to name OTHER repos' artifacts — that is the mode working, not a scope leak — and note a slug is immutable once minted. |
| `export_augmentations` | Exports each augmentation's **shape** (never its `params`) to a committed sidecar and stamps `expects_augmentation:` to name it, so another machine's `reindex` re-attaches it. It exports only rows THIS catalog holds: run it on the machine that has them. |

## doc — Event Log
<!-- serves: doc.event_create, doc.event_list -->

Events are immutable, append-only, anchored to git commits.

```
doc(action="event_create", id="...", event={kind: "note", payload: {...}})
doc(action="event_list",   id="...", kinds=["note", "verdict"])
```

Event kinds: `note`, `reviewed`, `status_change`, `field_patch`, `superseded_by`,
`external_signal`, `intent`, `verdict`.

A document with `single_writer: true` in its frontmatter (a YAML boolean) also keeps its
`note`, `verdict`, `intent`, `reviewed` and `external_signal` events as text. Each event is
one `### <kind> — <UTC time> — <author>` section under a `## Events` heading at the end of
the body. The text goes in before the row commits, and the response names the outcome in
`text_twin`: `written`, or `skipped: <reason>`. A failed text write is an error and records
no row. A ledger and an entry document ignore the flag.

**`field_patch` is where body forensics live on a checkout that has not opted in.** Every
body write there records one, with `payload={field: "body", prev_bytes, new_bytes,
edits_count, mode, forced, replaced_subsections}`. `prev_bytes`/`new_bytes` are whole-file
aggregates, so a `replace` that destroyed a child while growing the file reads as a benign
append — **`replaced_subsections` is the only field that reveals it.** Query the history with
`doc(action="event_list", id=X)`. On an opted-in checkout a body write records no
`field_patch` event: the file and git are the record, and the only catalog write is the
refresh of an existing row at the same path.

---

## doc(action="graph") — Relationship Map
<!-- serves: doc.graph, doc.link -->

```
doc(action="graph", id="...", depth=2, rels=["implements", "supersedes"])
```

Returns BFS traversal of linked artifacts up to `depth` (1–3).

`doc(action="link")` also writes one line `**<Label>:** [[key]]` under a `## Relations`
heading at the end of the source document. The label is the rel in sentence case:
`depends_on` gives `Depends on`. The line goes in before the row. The result names the file
written by `key` and `rel_path`, `id` too where the key cannot name it (`abs_path` where no
index is derived): a plain link returns
`{status: "ok", ...}`, a skipped line `{ok: true, text_twin: "skipped: <reason>", ...}`, and
a `supersedes` link an object with `text_twin`. The same link twice
leaves one line and one row.

---

## Worktree overlay
<!-- serves: librarian.merge_worktree -->

A session running from a linked git worktree gets a live overlay onto the
main checkout's catalog instead of a wholesale fork:

- **Overlay reads:** a worktree session sees main-repo artifacts live until
  it writes one. `find`/`get` dedup shadow vs. main — where both exist for
  the same lineage, the shadow wins and is annotated `"overlay": true`.
- **Fork-on-first-write:** the first mutating call (`update` unless the checkout opted in,
  `doc(event_create)`, `doc(action="augment")`, `link`) against a main-root artifact
  from a worktree session forks it — seeds a shadow row at the worktree path,
  a `worktree_fork` event carrying the fork-time base params/frontmatter, and
  a `worktree_of` lineage link. Every write after that lands on the shadow.
  `append_entry` never forks: an id allocation (params or prose) on a main ledger from a
  worktree is refused (a ledger born in the worktree is not), with a hint to repeat the call
  with the main row's id and `workspace=<main root>`.
  `delete`/`move` on a main-root target from a worktree session are refused —
  merge or act from the main checkout instead.
- **Merge:**
  ```
  librarian(action="merge_worktree", root="/repo/.worktrees/feat", dry_run=true)
  ```
  Folds each shadow's delta (vs. its fork-time base) onto its main twin,
  reseats worktree-born rows, and closes the registration. Drop `dry_run`
  to write; `abandon=true` instead drops the shadows and marks the
  registration abandoned (an entry held only in params is lost; one in the
  markdown stays in its file). A renumber of an id the worktree's source defines
  by heading is skipped and the registration stays active; the conflict's
  `source` says which source decided. When the worktree's file (or its branch
  tip) defines the id, `abandon` is the only exit. When main's file stood in
  because the source could not be read, make the worktree's file readable or
  restore its branch at its tip and merge again, or `abandon`.
- **`doctor`'s `worktree_scoped_row` / `fix=reseat_worktree`** applies only
  to worktree-scoped rows with no active registration. A
  registered row's violation carries `"registered": true` and a hint
  pointing at `merge_worktree`; `reseat_worktree` skips those rows rather
  than reseating them.

### Opted-in checkout
<!-- serves: librarian.merge_worktree -->

On an opted-in checkout `update` and `delete` take `id` as a key and resolve it over the derived
index. They edit the file in the session's own checkout: from a linked worktree that is the
worktree's file, and nothing forks (no shadow row, `worktree_fork` event or `worktree_of`
link). Their only catalog write keeps an existing old row at that path in step (`delete` drops
it with its cascade), and they record no `field_patch`. `delete` refuses an id whose file is gone.
Every `doc` write there holds `.codescout/checkout.lock` for the whole call. Typed events, links,
params and citations keep old rows, made on demand (`append_entry` allocates from the file; in a
worktree such a write forks the main checkout's row and `merge_worktree` folds it). `update`'s
`params`, `commit_refresh` and an entry-prefix claim apply in the main checkout to the document's
existing row and are refused when it has none; a worktree refuses them. Once every checkout of
its umbrellas has opted in, `reindex` and `create` make no rows (`create` with `augment` does)
and doctor lists the row checks under `not_run`.
`CODESCOUT_DERIVED_WRITES=0`, read once at server start (once per CLI process), sends all of
this back to the old arm, and rows are kept.

Box writes (`add`, `now`, `edit`, `close`, `supersede`, `reaffirm`, `promote`, `end`) also run
from a linked worktree there, in its own folder, for an unbatched box only. A batched
box needs the main checkout. An unbatched `commit: new-entries` add made in a
worktree commits on the worktree's branch.

## Archiving / Moving Trackers
<!-- serves: doc.move, doc.delete -->

Archive flow (status flip + git mv to docs/trackers/archive/) goes through
`doc(action="move", new_rel_path=...)`, the safe path — it updates the catalog atomically.

**A move mints a new id.** Catalog identity is `id = sha256(abs_path)`, so a move
re-keys the file. `move` seeds the row at the new id, grafts its events, links,
observations and augmentation across, and drops the old row — one call. The response
reports both ends:

```
{"id": "<new>", "previous_id": "<old>", "id_changed": true, "id_repair_error": null,
  "history_grafted": {"events": 3, "links": 1, ...},
  "stage_together": ["<old>", "<new>"], "stage_hint": "...", "moved": true}
```

`id_repair_error` is null unless the file's `id:` could not be rewritten after the rename
(read-only file, symlink); the move stands.

**Stage both halves: `git add -- <old> <new>`; confirm both lettered in column 1 of `git
status --short` — one `R`, or `D`+`A`. Never `R` alone: a *similarity*
verdict straddling git's 50% cutoff either way, present when stale.**

Two consequences:

- **Re-point prose that cites the old id**, in the same commit as the move.
  `inbound_id_citations` lists up to 20; `inbound_id_citation_count` gives the total.
- **Do not cache an id across a move.** The old id stops resolving immediately;
  a later call with it returns `unknown id`.

A bare `git mv` skips all of this: the row keeps pointing at the vanished path, and
the next `reindex` mints a fresh id for the new one — with no graft, so the events go
with the old row.

To remove an artifact entirely, `doc(action="delete", id=...)` deletes the file **and**
the catalog row, cascading (FK `ON DELETE CASCADE`) to its augmentation,
links, observations and events — no orphaned rows. The artifact must live under a managed
workspace root; a missing file is tolerated (row dropped) unless the checkout opted in. Prefer `move` for relocation — `delete` is irreversible.
## Common Mistakes

| Mistake | Fix |
|---------|-----|
| `read_file("docs/trackers/foo.md")` | `doc(action="find", semantic="foo")` then `doc(action="get", id=...)` |
| `git mv docs/trackers/foo.md docs/archive/foo.md` | `doc(action="move", id="<id>", new_rel_path="docs/archive/foo.md")` — bare git mv orphans the catalog record |
| `doc(action="update", patch={"rel_path":"..."})` | `doc(action="move", id="<id>", new_rel_path="...")` — `rel_path` is not patchable via `update` |
| `filter={"eq":{"field":"kind","value":"tracker"}}` | `filter={"kind":{"eq":"tracker"}}` — leaf is `{field:{op:value}}` not `{op:{field,value}}` |
| `filter={"in":{"field":"title","value":[...]}}` | `filter={"title":{"in":[...]}}` — same inverted-format mistake |
| `doc(action="create")` without active project AND without `repo` | Either activate a project via `workspace(action="activate", path=...)` OR pass `repo="<workspace-root-name>"` |
| `scope="all"` without umbrella | Use `scope="repo"` to widen beyond current project |
| Creating without searching first | `doc(action="find", semantic="...")` — prevent duplicates |
| Forgetting `commit_refresh=true` after writing a refreshed body | Pass it in the same `doc(action="update")` call |

---

## Runtime tips

Operational reference — caps and limits, scope-hint fields, `contains`/`prefix`
SQL semantics, augmentation gather sources + `[LIVE]` mechanics, where the
catalog DB lives (and what is *not* in the repo), per-project classifier
overrides, and event-authorship discipline — lives in a dedicated on-demand
topic so this guide (delivered by section on `doc` calls)
stays lean:

→ **`get_guide("librarian-runtime")`**
