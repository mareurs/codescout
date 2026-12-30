# Semantic Search Tools

Semantic search lets you find code by meaning rather than by exact name or
keyword. Instead of knowing what a function is called, you describe what it
does — "retry with exponential backoff", "authentication middleware", "how
errors are serialized to JSON" — and the tool finds the most relevant code
chunks in the project.

The backend stores vector embeddings in **Qdrant** (default `http://127.0.0.1:6334`,
collection `code_chunks`), keyed by project id. Retrieval is hybrid: a dense leg
and a sparse SPLADE leg fused by Reciprocal Rank Fusion, with an opt-in
cross-encoder reranker. See [The Retrieval Stack](../concepts/retrieval-stack.md)
for the services and their endpoints.

The embedding model is configurable (see
[Project Configuration](../configuration/project-toml.md)). The default is
`local:AllMiniLML6V2Q`, which runs in-process and needs no server — a dense
endpoint is only required when you point at a remote model.

> **The SQLite backend is gone.** Earlier versions stored vectors in
> `.codescout/embeddings.db` via sqlite-vec. That path is retired; the file is a
> legacy artifact and nothing writes it. Anything still reading it — including
> codescout-companion's session-start drift warnings, which query a `drift_report`
> table that is no longer populated — is reading a dead surface. Tracked in
> `docs/trackers/2026-05-07-legacy-retrieval-removal.md`.

You must build the index before searching. Run the shell command `codescout index`
(through `run_command`) once, then `search_by_description` as many times as you like.
Incremental re-indexing is cheap: only files that changed since the last run are
re-embedded. The build runs to completion and prints its report;
`codescout index --status` shows the index state at any time.

> **See also:** [Semantic Search Concepts](../concepts/semantic-search.md) — how
> chunking, embedding, and scoring work; when to use semantic search vs symbol
> tools. [Setup Guide](../semantic-search-guide.md) — step-by-step configuration
> and indexing walkthrough.

---

## `search_by_description`

**Purpose:** Find code, docs, and trackers by description or code snippet. Returns
ranked chunks with file path and line range, code before documents.

**Parameters** — mirrors `SemanticSearch::input_schema` in
`src/tools/semantic/semantic_search.rs`:

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `query` | string | yes | — | Natural language description or code snippet to search for |
| `path` | string | no | — | Exact file or directory relative to the selected index root, such as `buddy/`. Applied before ranking and paging. |
| `limit` | integer | no | `10` | Maximum number of results to return |
| `offset` | integer | no | `0` | Skip this many results (for pagination) |
| `scope` | string | no | `"project"` | `"project"`, `"libraries"` for all libraries, `"lib:<name>"` for one, `"all"` for everything |
| `archived` | string | no | `"exclude"` | Select `"exclude"`, `"only"`, or `"include"` for Markdown files under an `archive/` directory. |
| `include_docs` | boolean | no | `true` | Include indexed Markdown, including docs and trackers. Code and documents then share `limit`: see below. |
| `project_id` | string | no | — | Filter to a workspace sub-project id. A sub-project with no index of its own is searched in the index of the workspace root, under its directory, and `scope_note` says so; the same holds without `project_id` for a session focused on that sub-project. Result `file_path`s are relative to the root `read_file` resolves against, not the sub-project, so they feed `read_file` unchanged: workspace-root-relative from the workspace root, `../<member>/...` from a sibling member, and member-relative when the call is pinned to the member (`workspace=<member root>`) or the session is focused on it. |

Use `archived="only"` to search just archived Markdown. With `include_docs=true`,
use `archived="include"` to search live and archived documents together. Calls with
`include_archived=true` select `include` when `archived` is omitted.

Two parameter details are easy to get wrong:

- **`include_docs` defaults to `true`.** Pass `include_docs=false` to focus on code.
  With documents included, code and documents are ranked apart and share the places of
  `limit`: code gets half and any odd place, documents the rest (5 and 5 of 10). A kind
  with too few hits leaves its places to the other. `offset` turns the pages of both.
- **The project filter is `project_id`, not `project`.** There is no `project`
  parameter on this tool, and an unknown key is ignored rather than rejected, so
  passing `project` silently searches unfiltered. (`memory` *does* accept
  `project` as an alias for `project_id`; `search_by_description` does not.)

**Example:**

```json
{
  "query": "retry with exponential backoff",
  "limit": 5
}
```

**Output:**

```json
{
  "results": [
    {
      "file_path": "src/embed/remote.rs",
      "start_line": 42,
      "end_line": 68,
      "source": "stack",
      "content": "async fn with_retry<F, Fut, T>(mut f: F, max_attempts: u8) -> anyhow::Result<T>..."
    }
  ],
  "total": 1,
  "archived": "exclude",
  "truncated": false
}
```

`results` is one flat list: code first, then documents (Markdown), each group by its own
relevance. So the first document is not a weaker match than the code above it. Inside a group,
a second chunk of a file comes after the first chunk of each file, and a test file comes after
the other files: see [File Diversity](semantic-search-diversity.md). The text
rendering puts `Code:` and `Documents:` above the groups when a page holds both.

Hits with an equal rank score are ordered by file path and start line, so the same query on
the same index gives the same list. On the hybrid stack, a tie at the depth of one leg
(dense or sparse) can still move a hit.

Field order is identity → location → metadata → content, so the bulk payload
comes last.

**There is no `language` field, and `score` is present only when it measures
relevance** (a cross-encoder with `CODESCOUT_RERANK=1`, or a dense-only stack);
when there is none — or when `CODESCOUT_RERANK=1` failed and search fell back
to un-reranked order — `score_note` says why. The default hybrid stack omits it
deliberately rather than by oversight: fused ranks come from Reciprocal Rank Fusion,
which sums `1/(k + rank)` across legs. Those values are **rank-derived, not
similarity-derived** — they are not comparable across queries and carry no
absolute meaning, so a threshold like "above 0.85 is a strong match" would be
actively misleading. Judge relevance by rank order within a group and by reading the chunk.

`source` is omitted when it would be `"project"`, and is `"stack"` for ordinary
hits from the retrieval stack.

Search semantic memories with `memory(action="read", query=...)`.

**Envelope fields:**

| Field | When present | Meaning |
|---|---|---|
| `results` | always | The ranked hits |
| `total` | always | Number of results **in this page**, not the corpus match count |
| `archived` | always | The archive filter applied to this query |
| `truncated` | always | `true` when the page fills `limit` or eligible hits may lie past the bounded search window |
| `truncated_hint` | when `truncated` | Advice to raise `limit` or narrow the query |
| `more_files` | when further files matched and the answer stays inline | Up to 10 files that rank after the page, as `path:start-end`, code first, with no text |
| `hidden_archived` | when above 0 | Archived hits skipped ahead of the page cutoff in `exclude` mode |
| `include_archived_hint` | when `hidden_archived` is set | Suggests `archived="include"` |
| `scope_note` | when a sub-project has no index of its own | Names the directory that was searched in the index of the workspace root |

`truncated` exists because KNN over a large index almost always has more relevant
chunks behind a full page — without it, `total` reads as "this is everything."

**Worktree state fields** — only when searching from inside a linked git worktree:

| Field | Meaning |
|---|---|
| `drift_note` | Main was reindexed after this worktree's delta was built, so results for unchanged files may reflect main's newer content. Re-run `codescout index` here. |
| `approximate_note` | The worktree has no delta index, so the results come from main's index with the files changed in the worktree or in main left out. The note names how many files. Run `codescout index` here to search them. |
| `worktree_state_warning` | The delta has chunks but no recorded dirty paths — an inconsistent state. Main was queried with no path exclusions and may serve stale chunks. Or the reverse: changed files are recorded, but the delta has no chunks, so these files may be missing from the results. Re-run `codescout index` here to repair both. |
| `main_never_indexed_note` | Main has no indexed chunks at all, so every result comes from this worktree's delta. Run `codescout index` in the main checkout. |
| `hint` | Set only when the worktree has no delta index and main's index cannot stand in for it: main holds no chunks, or the changed files cannot be listed, or more than 500 changed. The response has zero results and this explains why. |

These are rendered ahead of the result rows on purpose: the compact-summary path
truncates from the tail, so state fields placed after the rows would be dropped by
any response large enough to overflow.

**Tips:**

- Use `search_by_description` when you know the concept but not the exact name — "where
  is the JWT decoded", "rate limiting logic", "connection pool initialization".
- Paste a code snippet as the `query` to find similar code elsewhere. Useful for
  spotting duplication or locating the canonical version of a pattern.
- Getting nothing for a concept you know is documented? Check that the call does not pass
  `include_docs=false`.
- If results look stale, `codescout index --status` reports whether the index is
  behind HEAD via its `git_sync` block.
- For finding a symbol by name, `symbols` is faster and more precise. Semantic
  search is for concepts, not identifiers.

### Workspace project scoping

```json
{ "tool": "search_by_description", "arguments": { "query": "auth flow", "project_id": "frontend" } }
```

Omit `project_id` to search the active project. See
[Multi-Project Workspaces](../concepts/multi-project-workspace.md) for setup.
---

## Building the index: `codescout index`

**Purpose:** Build or incrementally update the semantic index of the project. Not an MCP
tool: run it as a shell command through `run_command`.

**Flags:**

| Flag | Description |
|------|-------------|
| `-p, --project <DIR>` | Project root (defaults to the working directory) |
| `--force` | Force a full reindex, ignoring cached file hashes |
| `-y, --yes` | Index a broad or oversized root without asking (see [Index Scope Guard](../concepts/index-scope-guard.md)); conflicts with `--status` and `--verify` |
| `--status` | Print the index status as JSON instead of building (see `index_status` below) |
| `--verify` | Print the index verification as JSON instead of building (see `index_verify` below) |

**Example (incremental update):**

```sh
codescout index
```

**Output:** the build runs to completion and prints its report. In a linked git worktree
it builds that worktree's delta index. `codescout index` builds the project, not a library: with
`[libraries] auto_index = true` in `.codescout/project.toml`, a `search_by_description` over a
registered library (`scope="lib:<name>"`), or registering it, starts its index in the background.

**Tips:**

- Run `codescout index` once when you first activate a project, then again
  after large refactors or when many files have changed.
- Incremental mode (the default) uses a git diff → mtime → SHA-256 fallback chain.
  Safe to run frequently — unchanged files are skipped at negligible cost.
- Use `--force` after changing the embedding model. A different model produces
  incompatible vectors, so a full reindex is required.
- **Inside a linked git worktree, `codescout index` is what makes
  `search_by_description` work there** — it builds that worktree's delta index. Nothing
  else does.
---
## `index_status`

`IndexStatus` is the tool body behind `codescout index --status`. **Not registered as
an MCP tool.** Run `codescout index --status`.

**Purpose:** Report whether the project is indexed and queryable, with chunk and
file counts read live from Qdrant, plus optional in-flight progress and git-sync
state.

**Parameters:** none. `IndexStatus::input_schema` declares no properties — earlier
versions of this page documented `threshold` and `path`, and neither exists.

**Example:**

```sh
codescout index --status
```

**Output — indexed:**

```json
{
  "indexed": true,
  "queryable": true,
  "project_id": "codescout",
  "collection": "code_chunks",
  "file_count": 47,
  "chunk_count": 312
}
```

**Output — nothing indexed yet:**

```json
{
  "indexed": false,
  "project_id": "codescout",
  "message": "No chunks indexed for project 'codescout' in collection 'code_chunks'. Run codescout index."
}
```

**Output — retrieval stack unreachable:**

```json
{
  "indexed": false,
  "project_id": "codescout",
  "message": "Retrieval stack offline: <error>. <fix for the active backend>"
}
```

`indexed: false` therefore has two distinct causes — an empty index and an
unreachable retrieval stack. The `message` is what tells them apart, so read it rather than
branching on the boolean alone. The sentence after `<error>` is the fix for the active
backend: `Run \`./scripts/retrieval-stack.sh up\` to start the retrieval stack.` on Qdrant, and
`verify CODESCOUT_EMBEDDER_URL and EMBED_API_KEY` on the lite stack, which has no daemon to start.

**Optional blocks.** When a build is running or has finished this session, an
`indexing` block is attached:

```json
{
  "indexing": { "status": "running", "done": 120, "total": 470, "eta_secs": 38 }
}
```

```json
{
  "indexing": {
    "status": "done",
    "files_indexed": 3,
    "files_deleted": 0,
    "detail": "3 deleted",
    "total_files": 47,
    "total_chunks": 312
  }
}
```

`{"status": "failed", "error": "…"}` on failure. Note the nesting: these counts are
**inside** `indexing`, and the authoritative totals are the top-level Qdrant
`file_count` / `chunk_count`.

**Staleness** arrives as a `git_sync` block, not a top-level `stale` flag:

```json
{ "git_sync": { "status": "behind", "behind_commits": 3 } }
```

### Drift scoring is not part of this response

Earlier versions of this page documented a `drift` array here and a `drift_summary`
on `codescout index`, gated by a `drift_detection_enabled` key in
`.codescout/project.toml`. **Neither field is emitted, and the key is gone** —
retired 2026-08-15 once it was confirmed that nothing in `src/` had ever read it.
An existing `project.toml` that still sets it parses fine; the key is ignored.

What exists today is narrower and lives on `search_by_description`: `drift_note`, which
fires when a worktree's delta index is older than the main index it overlays. See
the worktree state fields above.

> **See also:** [Dashboard](../concepts/dashboard.md) — the Overview page surfaces
> index staleness without a tool call.

## `index_verify`

`IndexVerify` is the tool body behind `codescout index --verify`, and — like the two
above — **not registered as an MCP tool**. Run `codescout index --verify`.

**Purpose:** check the semantic index against the filesystem and report coverage,
orphaned rows, and chunks stored without a vector. It also checks the *memory*
collection, which leaks differently and is the reason the check exists in this shape
(below).

**Read-only by construction, and that is the design rather than a limitation.** A
negative result must never authorise a deletion: a bad filesystem walk reporting
every file as an orphan would, if this pruned, destroy a live index. Repair stays
with `codescout index`, whose prune runs against a walk it performed itself.

**Parameters:** none.

**In a linked worktree** it checks the worktree's files against what
`search_by_description` reads there: main's index minus the excluded paths, plus the
delta. `project_id` is then the delta id and `main_project_id` names main's.
`worktree_state_warning` appears when the delta holds chunks but no dirty paths are
recorded. The `memories` block counts what memory search reads there: the topics and
points of both checkouts (see [Linked worktrees](memory.md#linked-worktrees)).

**Example:**

```sh
codescout index --verify
```

**Output:**

```json
{
  "verdict": "incomplete",
  "project_id": "codescout",
  "collection": "code_chunks",
  "expected_files": 1383,
  "stored_files": 1379,
  "missing_count": 4,
  "missing_sample": ["src/foo.rs"],
  "orphan_count": 0,
  "orphan_sample": [],
  "empty_eligible_dirs": [],
  "chunks_without_vectors": 0,
  "git_sync": { "status": "behind", "behind_commits": 0 },
  "memories": { "on_disk": 23, "in_store": 18, "missing_count": 5, "...": "..." },
  "hint": "Index is level with HEAD but missing 4 eligible file(s). Run codescout index."
}
```

### The verdict, and why the ordering matters

`verdict` is one of three values, derived from the axes above so that readers do not
have to reconcile six independent fields inconsistently:

| verdict | meaning |
|---|---|
| `complete` | Level with HEAD and covering every eligible file. |
| `stale` | Behind HEAD; the missing files are explained by the pending commits. |
| `incomplete` | Genuinely broken — see below. |

The `stale` arm sits **before** the missing-file check on purpose. An index behind
HEAD is *expected* to be missing the files those commits added, so calling that
"incomplete" would cry wolf on almost every project almost all the time — and a check
that always complains gets switched off. Only an index level with HEAD and still
short is actually broken.

Two conditions outrank staleness entirely, because no number of pending commits
explains either: a chunk stored **without a vector** (it answers `chunk_refs` and
counts toward `codescout index --status`, but can never match a query) and an eligible
top-level directory with files on disk and none in the index. Both report
`incomplete` at any freshness.

`hint` names the one next action for the verdict rather than listing problems — a
report that says what is wrong without saying which command fixes it gets read as
noise.

### The `memories` block

The memory store is the other collection, and it fails in a way no store-side
instrument can see: `cross_embed_memory` is best-effort and non-fatal, so a failed
embed leaves the markdown on disk with **no point ever written**. There is no row to
enumerate, which is why this is checked against disk here rather than left to
`reembed_memories_in_place` — that walks `store.list()` and is blind to exactly the
memories that are lost.

Two details worth knowing before reading the numbers:

- **Shared topics only.** `cross_embed_memory` runs under `if !private`, so private
  memories have no point *by design* and would otherwise report as missing, every one
  of them, forever.
- **It degrades rather than propagates.** A memory-store outage yields
  `{"status": "unchecked", "reason": "…"}` instead of failing the call: the code index
  is this tool's primary subject, and an outage in the secondary one must not turn its
  report into an error.

`stale_count` counts the topics whose point holds another text than their file. A file that
git changes (a merge, a pull, a checkout) does not change the point, so a read by `query`
answers with the text from before. A workspace member can have files in two directories; a
point that equals either file is current.

For a single checkout, the hint points to `codescout migrate-memories --in-place`
for missing points and different texts, and `memory(action='delete', topic=<name>)` for
orphaned topics. The command takes the text of the files, also after a checkout of an older
branch, and keeps the anchors. It skips an empty or unreadable file.

Two projects of one machine can have the same name or member id in one store (Qdrant, or a
shared `CODESCOUT_SQLITE_DIR`). The project that owns the code index of that name, else the
first one that writes a memory, keeps the bare name as the key of its points. The other one
gets `<name>~<hash of its path>`. Its report and its searches name the points that are still under
the old key.
`codescout migrate-memories --in-place` there takes the topics from their files and copies, once,
the facts remembered before the split. A fact does not say which project wrote it, so read `copied`
of the `--dry-run` first. Preferences enter the system prompt and
can be the other project's, so it only names them in `preferences_not_copied`. It deletes nothing. In the report of
the owner, topics that the other project wrote before the split are orphans: run the command in
the other project first, then delete them. The key follows the path, so a project with such a key
that moves to another directory must run the command again, and its later facts stay under the
old key.

`two_names` appears for a workspace member whose `id` is not its own name, and names the edit
that gives it one: see [One name for a member](../concepts/multi-project-workspace.md#one-name-for-a-member).

In a linked worktree, the report covers both checkouts. Run `codescout index --verify`
from the main checkout to check its memory index separately. Apply repairs in the
checkout that owns the affected topics. The texts are not compared there: `stale_count`
is `null`.
