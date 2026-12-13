<!-- @seg runtime-guide-intro -->
# Librarian Runtime & Operational Reference

What a live librarian does that no single call shows: scope hints, where state lives, the
vector cache and classifier rules. The artifact model, filters and
write rules are in the [Librarian & Artifact Guide](librarian.md).

<!-- @seg scope-defaults-response-block -->
## Default scope details

`doc(find)` and `librarian(context)` default to the active project and hide archived and
superseded rows. The response's `scope` block names the scope applied; its `hints` block
counts the rows left out (`more_in_repo`, `hidden_archived`), and `expand` names the
arguments that fetch them.

<!-- @seg scope-umbrella-widen-hints -->
At `project` and `repo` scope a project in an umbrella gets `widen_to_umbrella`, outside
`expand`: `members` counts the umbrella's members (not documents) and `call` is
`scope="umbrella"`. In `doc(find)` `all` means the umbrella; in `librarian(context)` it is
literal.

<!-- @seg scope-semantic-find-coverage -->
On a derived-index checkout, `doc(action="find", semantic=…)` at `project` or `repo` scope
reads the checkout's own vectors, and the page carries `semantic_coverage: {embedded,
chunks}`: while `embedded < chunks`, run `librarian(action="reindex")`. At `umbrella` and
`all` it reads the store of each member that has opted in (`semantic_coverage_members` names
each one's coverage). `status` shows the progress rows of the checkout's vectors sidecar.

<!-- @seg writes-round-trip -->
## Writes round-trip

`doc(create)` and `doc(update)` write the file and nothing else: the next read refreshes the
derived index from it, never the reverse. `create`, `update`, `move`, `delete`,
`append_entry`, `event_create`, `link` and `rekey_prefix` edit files in the session's own checkout, and box writes go there too. On a checkout that has not committed the
opt-in line each of these writes, `augment` included, is refused with the line to commit. The
worktree rules and the `augment` refusal: see [Opted-in checkout](librarian.md#opted-in-checkout).
Every `doc` write on an opted-in checkout holds `.codescout/checkout.lock` for the
whole call.

<!-- @seg state-source-of-truth-table -->
## Where state lives (and what is *not* in the repo)

Each opted-in checkout's derived index and vectors sidecar sit under its `.codescout/`, are
gitignored, and are rebuilt from the committed files.

| State | Source of truth | Rebuilt from disk? |
|---|---|---|
| Documents (frontmatter, body text, links, events) | the `.md` file | Yes: every read refreshes the derived index from the files |
| Augmentation **shape** (`prompt`, `params_schema`, `entry_collection`, `append_mode`, `history_cap`) | the sidecar file under `docs/augmentations/`, declared by `expects_augmentation:` and authored by hand | Yes: every use reads the committed sidecar |

<!-- @seg state-augment-writes-nothing -->
- `doc(action="augment")` writes nothing: the sidecar under `docs/augmentations/` is a file you
  write and commit, and `create` refuses `augment` for the same reason.
<!-- @seg state-reindex-leaves-augmentation -->
- `reindex` never touches an augmentation. Codescout writes no augmentation params: repeating
  rows live in a box.
<!-- @seg state-move-relocates-file -->
- Relocate a file with `doc(action="move")`, a rename: its `expects_augmentation:` declaration
  goes with it.

<!-- @seg vector-cache-location-and-key -->
**Vectors have a cache of their own**, `vector-cache.db` in the librarian data directory
(`librarian/` in the platform's local data directory, or the directory of the file
`LIBRARIAN_DB` names): one file per user, shared by every repo, worktree and profile that uses
that directory. A row is keyed by the exact title and text embedded, the model string, the
text budget and the text-format version; the same text under any other of these never hits.
Two servers behind one model name share a key, so after the weights behind a name change,
remove the cache as below and run `reembed=true` in each project.

<!-- @seg vector-cache-fill-and-miss -->
The cache fills only from text that is embedded: a new or changed file, or a `reembed=true`
reindex (which skips cache reads and rewrites the rows). A moved or copied file and a rebuilt
vector store take vectors from it without calling the embedder. With a remote embedding server the
first lookups of a process can miss once, until the server reports its vector size. The cache
holds no fact about any document, so losing it costs embed calls only.

<!-- @seg vector-cache-embedded-count-and-failure -->
`derived_embed.embedded` counts only vectors the embedder made; `from_cache` counts the rest.
A failing cache never fails a reindex: a failed lookup becomes an embed, a failed write drops
that batch's rows, and a cache that failed to open shows as `derived_embed.cache: "unavailable"`
and is retried by the next reindex.

<!-- @seg vector-cache-growth-and-removal -->
The file is never pruned: it grows about 3 KB per distinct embed input at 768 dimensions.
To remove it, stop every codescout process, then delete `vector-cache.db`,
`vector-cache.db-wal` and `vector-cache.db-shm`.

<!-- @seg classifier-overrides -->
## Per-project classifier overrides

`<project>/.codescout/librarian.toml` may declare `[[rule]]` entries that classify its own
paths. Project rules win over workspace rules (`workspace.toml`), which win over the built-in
defaults; within a tier the first match wins, so order rules most-specific-first.

<!-- @seg classifier-rule-fields-table -->
| Field | Required | Effect |
|---|---|---|
| `glob` | yes | Repo-relative glob; `**` spans directories, `*` does not cross `/`. |
| `kind` | yes | Kind for a match, used only when the file's frontmatter sets none. |
| `status` | no | Initial status, likewise a fallback. |
| `time_scope` | no | e.g. `dated_snapshot` for review or research memos. |
| `tags` | no | Unioned into the file's own `tags:`, never replacing them. |

<!-- @seg classifier-tags-flag-family -->
`tags` therefore flag a family of files by path without touching per-file metadata:

```toml
[[rule]]
glob = "src/**/*.md"
kind = "doc"
tags = ["embedded-docs"]
```

<!-- @seg classifier-find-family-by-tag -->
`doc(action="find", filter={"tags": {"contains": "embedded-docs"}})` finds the family.

<!-- @seg cross-session-tracker-behavior -->
## Trackers as cross-session behavior

An augmented tracker's standing `prompt` and `params` travel with the artifact, so it tells
the agent of every session how to maintain durable state, where a skill shapes one session. A
**reflective tracker** goes further: its body is the specification the next session reads and
follows.
