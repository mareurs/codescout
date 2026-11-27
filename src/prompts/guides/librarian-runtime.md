# Librarian Runtime & Operational Reference

What a live librarian does that no single call shows: scope hints, where catalog state
lives, the vector cache, gather sources and classifier rules. The artifact model, filters and
write rules are in get_guide("librarian").

## Default scope details

`doc(find)` and `librarian(context)` default to the active project and hide archived and
superseded rows. The response's `scope` block names the scope applied; its `hints` block
counts the rows left out (`more_in_repo`, `more_in_umbrella`, `hidden_archived`), and
`expand` names the arguments that fetch them.

`more_in_workspace` is not in `expand`: it counts rows beyond the umbrella, which no `scope`
reaches (in `doc(find)` `all` means the umbrella; in `librarian(context)` it is literal). To
read them, activate the owning project.

A call that reads a checkout's derived index reports neither `more_in_umbrella` nor
`more_in_workspace`. At `project` and `repo` scope a project in an umbrella gets
`widen_to_umbrella` instead, also outside `expand`: `members` counts the umbrella's members
(not documents) and `call` is `scope="umbrella"`.

On a derived-index checkout, `doc(action="find", semantic=…)` at `project` or `repo` scope
reads the checkout's own vectors, and the page carries `semantic_coverage: {embedded,
chunks}`: while `embedded < chunks`, run `librarian(action="reindex")`. At `umbrella` and
`all` it reads every member's store when every member has opted in
(`semantic_coverage_members` names each one's coverage); otherwise the whole call answers
from the catalog and says so. `status` shows derived progress as rows with
`"store": "derived"`.

## Writes round-trip

`doc(create)` and `doc(update)` write the file first, then re-index; `reindex` rebuilds the
catalog from disk, never the reverse. `create`, `update`, `delete`, `append_entry`,
`event_create`, `link` and `rekey_prefix` edit files in the session's own checkout (box writes there too, and a
batched box records in that worktree's own state folder). `augment` stores in the main
checkout's row, and a linked worktree refuses it. On a checkout that has not committed the
opt-in line each of these writes, `augment` included, is refused with the line to commit:
get_guide("librarian") § *Opted-in checkout*. `event_create`, `link` and an `append_entry`
with `cites` keep old rows, made on demand. `move` asks no
opt-in. Every `doc` write on an opted-in checkout holds `.codescout/checkout.lock` for the
whole call.

## Augmentation runtime details

`doc(action="gather")` reads the sources its params name: `git_log`, `artifacts`,
`observations`, `file`, `grep`, `config_value` (`path`, `key`: one key of a TOML, YAML or
JSON file). An unknown source is skipped with a warning.

## Where catalog state lives (and what is *not* in the repo)

The catalog is one SQLite file, `librarian/catalog.db` under the platform data directory
(`~/.local/share/librarian/catalog.db` on Linux, `/tmp/librarian/catalog.db` without one), or
wherever `LIBRARIAN_DB` points. It is machine-local and not in the repository; a teammate who
clones the project gets only the markdown.

| State | Source of truth | Rebuilt from disk? |
|---|---|---|
| Artifact rows (frontmatter, body text) | the `.md` file | Yes, by `reindex` |
| Augmentation **shape** (`prompt`, `params_schema`, `render_template`, `entry_collection`, `append_mode`, `history_cap`) | the catalog, projected to a committed sidecar | Yes: `librarian(action="doctor", fix="export_augmentations")` writes the sidecar and declares it with `expects_augmentation:`, and `reindex` re-attaches it |
| Augmentation **params** (the live rows) | the catalog only | No: params churn, and committing them would bring back the params-vs-body drift the sidecar avoids |

- An augment leaves the body untouched, but a call that changes the shape writes through to
  the artifact's sidecar under `docs/augmentations/`: read its `git diff` as you would any
  generated file. A params-only merge leaves the sidecar byte-identical.
- Augmentations survive `reindex`, even `force=true`, and `reindex` restores an absent one
  from a declared sidecar. It repairs and never syncs: a live row is never overwritten, and
  `augmentations_restored` tells a run that repaired nothing from one with nothing to repair.
- A restored tracker comes back with its shape and no rows; params never travel.
- A file deleted and recreated gets a new `id` and orphans its augmentation. Relocate a file
  with `doc(action="move")`, a rename: its `expects_augmentation:` declaration goes with it.

**Vectors have a cache of their own**, `vector-cache.db` beside the catalog: one file per
user, shared by every repo, worktree and profile that uses that directory (`LIBRARIAN_DB`
moves it too). A row is keyed by the exact title and text embedded, the model string, the
text budget and the text-format version; the same text under any other of these never hits.
Two servers behind one model name share a key, so after the weights behind a name change,
remove the cache as below and run `reembed=true` in each project.

The cache fills only from text that is embedded: a new or changed file, or a `reembed=true`
reindex (which skips cache reads and rewrites the rows). A moved or copied file and a rebuilt
catalog take vectors from it without calling the embedder. With a remote embedding server the
first lookups of a process can miss once, until the server reports its vector size. The cache
holds no fact about any document, so losing it costs embed calls only.

`reindex` reports it as `embed_cache` (`status` `off`, `on` or `unavailable`, then `hits`,
`stored`, `errors`); `embedded` counts only vectors the embedder made. A failing cache never
fails a reindex: a failed lookup becomes an embed, a failed write drops that batch's rows,
each counted in `errors`, and a cache that failed to open is retried by the next reindex.

The file is never pruned: it grows about 3 KB per distinct embed input at 768 dimensions.
To remove it, stop every codescout process, then delete `vector-cache.db`,
`vector-cache.db-wal` and `vector-cache.db-shm`.

## Per-project classifier overrides

`<project>/.codescout/librarian.toml` may declare `[[rule]]` entries that classify its own
paths. Project rules win over workspace rules (`workspace.toml`), which win over the built-in
defaults; within a tier the first match wins, so order rules most-specific-first.

| Field | Required | Effect |
|---|---|---|
| `glob` | yes | Repo-relative glob; `**` spans directories, `*` does not cross `/`. |
| `kind` | yes | Kind for a match, used only when the file's frontmatter sets none. |
| `status` | no | Initial status, likewise a fallback. |
| `time_scope` | no | e.g. `dated_snapshot` for review or research memos. |
| `tags` | no | Unioned into the file's own `tags:`, never replacing them. |

`tags` therefore flag a family of files by path without touching per-file metadata:

```toml
[[rule]]
glob = "src/**/*.md"
kind = "doc"
tags = ["embedded-docs"]
```

`doc(action="find", filter={"tags": {"contains": "embedded-docs"}})` finds the family.

## Trackers as cross-session behavior

An augmented tracker's standing `prompt` and `params` travel with the artifact, so it tells
the agent of every session how to maintain durable state, where a skill shapes one session. A
**reflective tracker** goes further: its body is the specification the next session reads and
follows.
