# Multi-Project Workspace Support

codescout can manage multiple related projects from a single server instance.
This is useful for monorepos or closely related repositories where you want
cross-project navigation without running separate MCP servers.

## Registering projects

Projects are registered in `.codescout/workspace.toml` under a `[[project]]` table:

```toml
[[project]]
id = "backend"
root = "services/backend"

[[project]]
id = "frontend"
root = "apps/frontend"
```

Each entry requires `id` (unique name) and `root` (path relative to the workspace root).
The `languages` and `depends_on` fields are optional: `languages` restricts which LSP
servers are started for the project; `depends_on` lists project IDs whose symbols are
visible during cross-project navigation.

Each project gets its own LSP servers and memory store. The semantic index is one for the
workspace: `codescout index` at the root covers the files of every project, and a search with
`project_id` reads the part under that project's directory. `codescout index -p <project root>`
gives a project an index of its own, which its searches then use instead.

An index is stored under the project's `id` (the root's: `name` under `[project]` in
`project.toml`). On a Qdrant or a `CODESCOUT_SQLITE_DIR` shared by several repositories, codescout
records which repository built each one, and a project never reads the index of another repository
with the same name: a member falls back to the index of its workspace root, and a root is told which
repository owns the name and to choose another. A member opened as a root keeps its name: it is sent
to the index of its workspace, or told the edit below when it has two names.

### One name for a member

A server started in a member's directory does not use the `id`: it takes the name from the
member's own `project.toml`, or the name of the directory. When the two differ, the member has
two sets of memory points and two indexes, and each side misses what the other one filed.
`codescout index --verify` and `codescout migrate-memories` then answer with `two_names`, and
`codescout index` and a search that finds nothing under the name say the same. The note
names the fix: set `name` under `[project]` in the member's `.codescout/project.toml` to the
`id`, then run `codescout migrate-memories --in-place` and `codescout index` in the member. What
was filed under the old name stays in the store and is not read there again: topics come back
from their files, a remembered fact must be remembered again. The points of the member's linked
worktrees (`<name>@<worktree>`) stay behind too.

One name joins the two sides in a shared store: Qdrant, or one `CODESCOUT_SQLITE_DIR`. Without
one, sqlite-vec keeps the memory points of each directory in that directory, so a server at the
workspace root and one in the member still have points of their own. A `memory` delete with
`project_id` warns when a point stays in the member's.

### Declared projects and discovered projects

codescout finds projects by walking the workspace for build manifests (`Cargo.toml`,
`pyproject.toml`, `package.json` with scripts, and so on). A `[[project]]` entry adds a
member to that list. This is how a directory with no build manifest, or one that the walk
cannot see (for example a repository hidden with `.git/info/exclude`), becomes a project.
If a declared entry has no `languages`, codescout takes them from the files in the directory.

- The `id` of a project that the walk finds is the name of its directory. If another project
  or the workspace root has that name, the `id` is the path with `-` for `/`
  (`tools/api` becomes `tools-api`), or that path after the workspace's name (a member
  `shop` in the workspace `shop` becomes `shop-shop`).
- A project that the walk finds keeps its discovered `id`. A declared entry for the same
  root changes nothing. This is the normal case: onboarding writes every discovered project
  into `workspace.toml`.
- A declared entry is skipped, with a warning in the log, when its `root` is empty, is `.`,
  is absolute, contains `..`, is not an existing directory, leaves the workspace through a
  link, or is named by `exclude_projects`. It is also skipped when its `id` is empty,
  contains a path separator, or is already used by another project.
- A member that is its own git repository (it has a `.git` directory or file) keeps its
  memory in its own `.codescout/memories`, not in the parent's
  `.codescout/projects/<id>/memories`.

## Using project scope

Most tools accept a `project` parameter to scope the operation:

```
symbols("MyStruct", project: "backend")
semantic_search("authentication flow", project: "frontend")
memory(action: "read", project: "backend", topic: "architecture")
```

Omitting `project` uses the workspace-level context.

## Onboarding

Run onboarding once after registering projects:

```
Run codescout onboarding
```

codescout generates a per-project Navigation Strategy section in the system prompt so the
agent knows which files and entry points belong to each project. It also generates
cross-project semantic search scope guidance.

## Cross-project semantic search

The system prompt includes guidance on which `scope=` values to use for semantic search
across projects, so the agent does not need to guess project boundaries.
