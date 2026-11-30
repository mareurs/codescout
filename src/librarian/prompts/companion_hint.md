# Librarian — Workspace Doc/Spec/Plan Index

Cross-repo markdown registry. Indexes `.md` files across configured roots,
classifies them (spec/plan/memory/roadmap/adr/audit/handoff/runbook/doc/tracker),
serves them via filter AST, link graph, and packed-context bundles.

**Complementary to codescout.** Codescout = code symbols. Librarian = markdown
artifacts. Both live in the same workspace; reach for whichever fits the question.

## When to reach for librarian

- Looking for a plan, spec, ADR, runbook, tracker — **across all repos**.
- "What did we decide about X" / "is there a doc on Y" — `librarian` with `action=context`.
- Auditing plan lifecycle: which plans are draft / shipped / superseded.
- Cross-repo doc graph: "what supersedes this", "what implements that".

Don't use librarian for: code reading (use codescout), commit history (use git),
ephemeral session state (don't persist).

## Tool selection

| Want                                          | Use                     |
|-----------------------------------------------|-------------------------|
| List artifacts of one kind                    | `doc` with `action=find`, `kind` param |
| Multi-field filter (and/or/not)               | `doc` with `action=find`  |
| Read one artifact + previews + observations   | `doc` with `action=get`   |
| Edges from a node (filtered by direction/rel) | `doc` with `action=get`, `include_links=true`, `links_direction`, `links_rel` |
| BFS around a node (depth 1–3)                 | `doc` with `action=graph` |
| Topic → packed markdown bundle                | `librarian` with `action=context` |
| Write new artifact                            | `doc` with `action=create` |
| Write tracker artifact with augmentation      | `doc` with `action=create`, `kind=tracker`, `status=active`, `extra={expects_augmentation: "docs/augmentations/<flattened-path>.yaml"}`, then write that sidecar file and commit it: codescout reads the committed sidecar only (`create` refuses `augment`; params are refused, records go to a box) |
| Patch frontmatter or body                     | `doc` with `action=update` |
| Add relation edge (supersedes, implements …)  | `doc` with `action=link`  |
| Append observation note                       | `doc` with `action=event_create`, `kind=note` |
| Manual re-scan                                | `librarian` with `action=reindex` |
| Attach or change an augmentation              | write the sidecar the document declares with `expects_augmentation:` and commit it: codescout reads the committed sidecar only (`doc` with `action=augment` is refused) |
| List/find augmented artifacts                 | `doc` with `action=find`, `augmented: true` |

Example: `doc {action: "find", kind: "tracker"}` — live trackers in the
**active project** (default scope). Pass `scope: "all"` to widen.
## Filter AST (one-liner)

JSON tree. `{"and":[...]}` / `{"or":[...]}` / `{"not":{...}}` compose nodes.
**Leaf format: `{"field_name": {"op": value}}`** — field name is the key, operator is nested.
Examples: `{"rel_path": {"contains": "docs/trackers"}}`, `{"kind": {"eq": "spec"}}`, `{"tags": {"in": ["foo"]}}`.
Ops: `eq ne in nin gt lt gte lte contains prefix`.
`contains` on strings = `LIKE '%v%'` (title, rel_path, etc.); `prefix` = `LIKE 'v%'`; `contains` on `tags`/`owners` = array membership. Times = ms-epoch.
`rel_path` values are **repo-relative** (`docs/trackers`, never an absolute path) and anchored at a `/` boundary onto the stored absolute path; its four ordering ops (`gt lt gte lte`) are refused, not answered.
Allowed fields: `id, kind, status, repo, title, topic, time_scope, tags, owners, rel_path, updated_at, created_at, confidence`. Unknown fields rejected.
## Default scope (project, archived hidden)

Listing tools (`doc` with `action=find`, `librarian` with `action=context`)
default to **the active project's path** and **hide archived/superseded**
rows. The active project is whatever `workspace(action="activate", path=...)`
has set on the host.

Responses include a `scope` block (`{applied, abs_path, git_root, umbrella, …}`)
and `hints` listing how many extra rows live at wider scopes:

```
"hints": {
  "more_in_scope": 4,
  "more_in_repo": 4,
  "widen_to_umbrella": {"members": 2, "call": "scope=\"umbrella\""},
  "hidden_archived": 3,
  "expand": ["scope=\"repo\""]
}
```

- `more_in_scope` — matches in this scope beyond the returned page: raise `limit`,
  page with `offset`, or narrow the filter.
- `more_in_repo` — matches elsewhere in the enclosing git repo; `expand` names the
  `scope` that fetches them.
- `widen_to_umbrella` — at `project` and `repo` scope, a project with an umbrella
  gets it: `members` is the number of members in the umbrella (not of documents),
  `call` is `scope="umbrella"`. It is not in `expand`.
- `hidden_archived` — archived/superseded matches the default hides.

Widen by passing `scope: "repo" | "umbrella" | "all"`:

- `repo` — artifacts under the active project's enclosing git repo (nearest
  `.git` ancestor; falls back to project path).
- `umbrella` — artifacts under any member of the umbrella the active project
  belongs to (declared in `workspace.toml`).
- `all` — **an alias for `umbrella`** when the active project has one, and an
  error when it does not. Not a machine-wide escape hatch: umbrella is the
  widest scope any value reaches.

Surface archived rows with `include_archived: true`. An explicit `status`
filter wins over the archived-hide default.

**Umbrellas are user-declared in `workspace.toml`**:

```toml
[[umbrella]]
name = "my-platform"
members = ["/abs/path/to/svc-a", "/abs/path/to/svc-b"]
```

With no umbrellas declared, **both `scope: "umbrella"` and `scope: "all"` error** —
`all` requires an umbrella precisely so it cannot silently cross into unrelated
projects. Use `repo`.


## Gotchas

- **No file watcher.** Files added/moved outside `doc` `action=create`/`action=update` are
  invisible until `librarian` with `action=reindex`. On busy workspaces, reindex once at the
  start of a session.
- **`librarian` with `action=reindex` is project-scoped by default** (matching read tools).
  Pass `scope: "repo"|"umbrella"|"all"` to widen. `force=true` only wipes the
  targeted scope's rows — sibling-project rows under the same workspace root
  are preserved.
- **Per-project classifier overrides:** drop a `<project>/.codescout/librarian.toml`
  with `[[rule]]` entries to declare kinds for that project's paths without
  editing the global `workspace.toml`. Project rules > workspace rules > built-in defaults.
- **File is source of truth.** Catalog is a derived index; writes round-trip
  through frontmatter on disk.
- **Status flow:** `unknown → draft → active → (blocked ↔ active) → done →
  archived`. `superseded` is set automatically by `doc` with `action=link`, `rel="supersedes"`
  on the dst.
