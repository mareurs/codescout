# Memory

The `memory` tool gives the agent persistent, project-scoped storage. Notes written in one session are available in every future session, letting the agent build up knowledge about a codebase over time rather than rediscovering the same things repeatedly.

## `memory`

**Purpose:** Read, change and search two stores through one tool: memory **topics** (stable reference knowledge, Markdown files organised in sections) and **boxes** (lifecycle collections that record the state of a work stream, a finding or a decision).

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `action` | string | **yes** | — | One of: `"read"`, `"list"`, `"add"`, `"edit"`, `"now"`, `"close"`, `"drop"`, `"write"`, `"delete"`, `"reviewed"` |
| `topic` | string | for the topic routes | — | Path-like key, e.g. `"architecture"` or `"debugging/async-patterns"` |
| `box` | string | for the box routes | — | The key of a box, e.g. `"residuals"`. Pass exactly one of `topic` and `box` |
| `subject` | string | for `add`, `edit`, `now`, `close`, `drop` | — | A section heading (topic) or an entry title (box) |
| `kind` | string | for `add` on a box | — | One of the entry kinds the box's readme declares |
| `content` | string | for `add`, `now`, `close`, `write` | — | Markdown text: the text to append, the new `## Now` section, the reason for closing, or the whole topic |
| `old_string`, `new_string` | string | for `edit` | — | The passage to replace (it must occur once in the section or entry) and its replacement |
| `status` | string | for `close` | — | A terminal status the box's readme declares |
| `fields` | object | no | — | For `add` on a box: the entry's declared fields |
| `query` | string | for a search | — | Natural-language query. `read` with `box` needs one: without it the call is refused |
| `limit` | integer | no | `5` | For `read` with `query` (alone, or with `box`): the number of hits |
| `sections` | array | no | — | For `read` on a topic: only these sections |
| `force` | boolean | no | `false` | For `write`: bypass the shrink guard |
| `private` | boolean | no | `false` | If true, use the gitignored private store (personal notes not shared with teammates). Topics only: refused with `box` |
| `include_private` | boolean | no | `false` | For `list`: also return private topics — returns `{ shared, private }` instead of `{ topics }`. Refused with `box` |
| `project_id` | string | no | — | In a workspace: the sub-project whose memory to use. Topics only: refused with `box` (a box is reached through the call's `workspace`) |

There are five routes. Each has an example below.

| Route | Calls |
|-------|-------|
| Change one section of a topic | `add`, `edit`, `drop` with `topic` and `subject` |
| Replace a whole topic | `write` |
| Change a box entry | `add`, `edit`, `now`, `close` with `box` and `subject` |
| Search by meaning | `read` with `query`: alone it searches the memory store, with `box` that box |
| Look | `read` with `topic`; `list` (the topics); `list` with `box` (its live entries) |

---

### Topic sections: `add`, `edit`, `drop`

A topic is stable reference knowledge, so most changes touch one section. These three actions change one section and leave the rest of the topic as it is.

`add` appends `content` to the section `subject`, and creates the section at the end of the topic when it is missing:

```json
{
  "action": "add",
  "topic": "conventions/error-handling",
  "subject": "Tool errors",
  "content": "Expected, input-driven failures return a `RecoverableError` with a hint."
}
```

`edit` replaces `old_string`, which must occur once inside the section `subject`, by `new_string`:

```json
{
  "action": "edit",
  "topic": "conventions/error-handling",
  "subject": "Tool errors",
  "old_string": "with a hint",
  "new_string": "with a corrective hint"
}
```

`drop` removes the section `subject` with its subsections:

```json
{ "action": "drop", "topic": "conventions/error-handling", "subject": "Tool errors" }
```

**Output:** `"ok"`, or `{ "status": "ok", "warnings": [...] }` when the anchor step has something to say.

**Tips:** `add`, `edit` and `drop` change a topic that exists: a topic that does not exist is refused; create it with `write`. `add` creates a missing section at the topic's section level, or at the level the `subject` spells with `#` marks; a spelled level shallower than the topic's sections (`## X` on a topic whose sections are `###`) is refused, because it would move that level. For `edit` and `drop`, a `subject` that matches no section is refused and the error lists the nearest section names. A `subject` that matches two sections is refused for every verb. Text that would split its section is refused before anything is written: a heading of the section's level or shallower on any line of the text, outside a code fence; a code fence that the text opens and does not close; or a fence line that changes which lines of the rest of the topic are code. In a topic whose own fences do not balance (one is left open), every fence line reads as text, so a fence in the text hides no heading, and an `add`, `edit` or `drop` that would balance the fences is refused, because the topic does not show which fence is the stray one. To fix such a topic's fences, read it, close or remove the stray fence, and rewrite it with `write`. Until then, a change that leaves the fences unbalanced and changes no heading outside its section is accepted, for example an `add` of plain text. Use deeper headings inside a section, and `add` a sibling section under its own `subject`. The change keeps the topic's code anchors current for the edited section only. In a linked worktree, a topic that only the main checkout holds is refused: a worktree never writes there.

---

### `action: "write"`

Replace a whole topic.

**Example:**

```json
{
  "action": "write",
  "topic": "conventions/error-handling",
  "content": "# Error handling\n\n## Tool errors\nAll public functions return `anyhow::Result`. Errors are propagated with `?`. Only `main` and tool `call` methods convert to user-facing messages.\n"
}
```

**Output:** `"ok"`

**Tips:** Use `write` to create a topic or to rewrite one deliberately; use `add` or `edit` to change one section. `write` replaces the topic wholesale and preserves the previous bytes under the selected store’s `.history/<normalized-topic>.md/<uuid>.md.bak`. Backups stay outside the topic list and are gitignored. A write that keeps less than half of the topic is refused unless `force: true`; force still refuses unreadable or invalid UTF-8 old content and backup failures. Cooperating writers serialize; their changes are not merged. Keep history with the store when taking a backup.

---

### `action: "read"`

A single-topic read includes its available creation, edit and explicit verification dates before
the body. Codescout saves dates for tool writes and can recover dates for older tracked topics
from Git. A pending edit can leave the last edit date unknown. The header can also flag changed
anchors or edits since verification.

Retrieve a stored topic, search the memories by meaning, or search one box.

**Read a topic:**

```json
{ "action": "read", "topic": "conventions/error-handling" }
```

**Output (found):**

```json
{
  "content": "All public functions return `anyhow::Result`. Errors are propagated with `?`. Only `main` and tool `call` methods convert to user-facing messages."
}
```

Pass `sections` to read only some sections of the topic. A topic that does not exist returns a `RecoverableError` with the nearest topic names and a hint to call `list`.

**Search by meaning:** `query` with no `topic` and no `box` searches the memory topics.

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `query` | string | **yes** | — | Natural language query |
| `limit` | integer | no | `5` | Max results |

```json
{ "action": "read", "query": "how errors are handled in tools" }
```

**Output:**

```json
{
  "results": [
    {
      "id": "aa83d87b-8268-5dc5-9039-4e7447cabecd",
      "bucket": "structured",
      "title": "conventions/error-handling",
      "content": "RecoverableError is used for expected...",
      "similarity": "0.91",
      "created_at": "2026-03-08T10:15:00Z"
    }
  ],
  "count": 1,
  "has_more": false
}
```

In compact mode (default), `content` is truncated to a snippet. Use `detail_level: "full"` to get the complete text. A search with no hit names the store it searched.

> **Requires a configured embedding model.** A search fails gracefully if no embedding model is available. The topic actions (`read` with `topic`, `list`, `add`, `edit`, `drop`, `write`, `delete`, `reviewed`) work regardless. A topic is found by a search only if its last write reached the embedder.

**Search one box:** `box` with `query` searches that box's entries only. See [Boxes](#boxes).

**Tips:** Search at the start of a session to find relevant past decisions before starting work. Use `list` first to see what topics exist, then read only the ones that apply.

---

### `action: "list"`

List all stored memory topics for the active project.

**Example:**

```json
{ "action": "list" }
```

**Output:**

```json
{
  "topics": [
    "architecture",
    "conventions/error-handling",
    "conventions/naming",
    "debugging/lsp-timeouts",
    "onboarding"
  ]
}
```

**With private topics:**

```json
{ "action": "list", "include_private": true }
```

**Output:**

```json
{
  "shared": ["architecture", "conventions/error-handling"],
  "private": ["personal/wip-notes"]
}
```

With `box`, `list` returns the live entries of that box. See [Boxes](#boxes).

**Tips:** Call this at the start of a session to get an overview of what the agent already knows. Topics with slashes indicate sub-categories — scan the list for entries relevant to your current task.

---

### `action: "delete"`

Remove a memory topic that is no longer accurate or needed.

**Example:**

```json
{ "action": "delete", "topic": "debugging/lsp-timeouts" }
```

**Output:** `"ok"`, or `{ "status": "ok", "warnings": [...] }` when the topic file is deleted but something of the topic stays: its point in the semantic store could not be removed, a point stays under the other name of a [member with two names](../concepts/multi-project-workspace.md#one-name-for-a-member), or another copy of the file is still read (in the main checkout of a linked worktree, or in a workspace member's own `.codescout/memories/`). Each warning says what stays and how to remove it.

**Tips:** Delete memories when a refactor changes the architecture they describe, or when a bug they document has been fixed. Stale memories are worse than no memories. Deleting a topic that does not exist is a no-op. To remove one section of a topic, use `drop`.

---

### `action: "reviewed"`

Record an explicit verification of the topic. For shared topics, this also refreshes their code anchors.

**Parameters:**

| Name | Type | Required | Description |
|------|------|----------|-------------|
| `topic` | string | **yes** | The memory topic that was reviewed |
| `private` | boolean | no | Record verification in the private memory store |

**Example:**

```json
{ "action": "reviewed", "topic": "architecture" }
```

**Output:** `"ok"`

**When to use:** `workspace(action: status)` includes a `memory_staleness` section listing topics whose anchored source files have changed since the memory was last written. If you review the memory and confirm it is still accurate (the files changed but the memory's facts did not), call `reviewed` to acknowledge — this updates the file hashes without changing the memory content. If the memory is outdated, change it with `add`, `edit` or `write`, which re-anchor it.

---

### Boxes

A box is a folder of entries whose `readme.md` declares its entry kinds, its fields and its statuses (for example `residuals`). An entry records the state of a work stream, a finding or a decision. Pass `box` instead of `topic` to work on a box. `codescout box <key> show <entry>` includes creation and status dates, recorded changes, and overdue review or changed-anchor warnings when applicable. It shows the `Now` section when the entry has one. Without `Now`, it shows a body of up to 2,048 bytes or lists the headings of a longer entry. Use `--full` to read the entire body.

When promoting an entry to another collection, use `--kind` if the destination has no default kind. Supply that kind's required fields as flags, for example `codescout box <box>/<collection> promote <entry> --to quality/bugs --severity med`. The destination's schema validates the values before the promotion writes either entry. `--anchor` and `--distinct-from` work as in `add`; the anchors of the source go along where the destination takes them, and a note names one that is left behind.

**Which boxes exist.** `codescout box`, run in a terminal at the repository, prints a `collections:` list with one line per box key and its hot-entry count; `codescout box <key>` opens one box: its readme text, its hot view and its verbs. From a tool call, `doc(action="find", kind="collection")` returns the box readmes (title and path; the key is the name of the folder that holds the readme, for example `.../streams/residuals/readme.md` is the box `residuals`). An unknown key is refused by the `doc` tool's not-found answer.

> **A box needs the librarian runtime.** Every box change goes through the `doc` tool, so the box's own checks apply, and the `doc` tool exists only when the librarian runtime starts (it does, unless `LIBRARIAN_ENABLED=0` or `[librarian] enabled = false`). Without it a box call is refused and names that cause; topic calls still work.

> **An entry made through `memory` is not committed.** It is written to the working tree only. The answer says `"committed": false`, and its hint names the entry file: commit that file with git like any other file, by the repository's commit rule. `codescout box <key> add` does not commit it: that verb files a NEW entry, and the box commits the entry it files itself. Use it when you want an entry committed from the start.

> **Box writes in a linked git worktree.** In a worktree of an opted-in checkout, `add`, `edit`, `now` and `close` with `box` read and write the worktree's own files, and the main checkout's files are not touched. A checkout without the opt-in line (`/.codescout/derived.db*` in its root `.gitignore`) is refused and nothing is written: an `add` with that line to add, and `now`, `edit` and `close` as well. `read` and `list` with `box` work in a worktree.

`add` files a new entry of `kind`, titled `subject`, with `content` as its body and `fields` as its declared fields. It is refused when a live entry has the same title, and the error names that entry. A *live* entry is one that `doc(find)` returns by default: archived, superseded and retired entries are hidden. Closed entries stay visible and editable.

```json
{
  "action": "add",
  "box": "residuals",
  "kind": "residual",
  "subject": "Timeout flake in the attribution gate",
  "content": "Seen twice on the shared checkout.",
  "fields": { "direction": "box" }
}
```

`now` replaces the `## Now` section of the entry `subject` with `content`, and adds the section when it is missing. A `Now` at another level (`### Now` under a `## Goal`) is the one replaced; the same holds for `Closed` in `close`. In an entry whose own code fences do not balance, a `now` or `close` that would balance them is refused; fix the fences with `edit` and `box`, which replaces `old_string` anywhere in the entry:

```json
{
  "action": "now",
  "box": "residuals",
  "subject": "Timeout flake in the attribution gate",
  "content": "Reproduced with TMPDIR on tmpfs; checking the lock timeout."
}
```

`close` sets a terminal `status` of the entry `subject` and writes `content`, the reason, as its `## Closed` section:

```json
{
  "action": "close",
  "box": "residuals",
  "subject": "Timeout flake in the attribution gate",
  "status": "done",
  "content": "The lock timeout was raised in the fix commit."
}
```

`edit` with `box` replaces `old_string` by `new_string` inside the entry `subject`. `read` with `box` and `query` searches that box only (without a `query` it is refused); `list` with `box` lists its live entries:

```json
{ "action": "read", "box": "residuals", "query": "attribution flake", "limit": 3 }
```

**Output of `add`, `edit`, `now` and `close`:** `{ "box": ..., "entry": { "title": ..., "path": ..., "id": ... }, "committed": false, "hint": ... }`. The `entry` of `add` also carries its `key`; `close` adds the `status` it set.

**Output of `read` and `list` with `box`:** `{ "box": ..., "dir": ..., "count": N, "entries": [{ "title", "status", "path", "id" }, ...] }`, plus a `note` when there is no entry, and, for a query, the `query`. A query also carries `has_more`: when it is true, more entries may match than `limit` let through, and `more_hint` says what to do: below `limit` 246 it names a larger `limit` (twice the one used, at most 246); from 246 up, the page that `doc(find)` returns is capped, and the hint says to refine `query`. Re-call with that `limit` or a narrower `query`.

**Tips:** A `kind`, a `status` or a field the readme does not declare is refused, and the error lists the declared values; `close` takes a terminal status only (`done` and `wontfix` in `residuals`). A `subject` that matches no live entry is refused and names the nearest entries.

---

### Per-project memory

In [workspaces](../concepts/multi-project-workspace.md), scope memory to a
specific project:

```json
{ "tool": "memory", "arguments": { "action": "read", "project_id": "backend", "topic": "architecture" } }
```

Omitting `project_id` reads/writes workspace-level memory.

---

> **Retired aliases.** `read_memory`, `write_memory`, `list_memories` and `delete_memory`
> were once separate tools. They are no longer registered — every one of them is an
> `action` on `memory`. This page documented them as "still registered" until 2026-08-31,
> which was false and broke CI's `Tool Docs Sync` job: that job diffs the tool names
> registered under `src/tools/**` against the `^#{1,2} \`name\`$` headings here, so a
> heading for a tool that no longer exists fails the build. Mention a retired name in
> prose if it helps a reader arriving from an old transcript; never give it a heading.

### Linked worktrees

A linked git worktree shares the main checkout's memory and keeps its own changes apart.

- A `read` of a topic, and a `read` with a `query`, see this worktree's memories and the
  main checkout's. A topic this worktree holds in the semantic store hides main's copy of
  the same name.
- A `write`, a section verb and a `delete` change only this worktree: its files, and its
  points under `<project>@<worktree>`. Main's copy shows through after a `delete`.
- A fact filed with the unadvertised `remember` action goes to the main checkout, because
  no file carries it back when the worktree is removed. `forget` can remove such a fact,
  and refuses a topic of the main checkout.
- A topic that a branch changed through git alone, and not through `memory`, is searched
  with main's text until it is written here or merged.

## Private Store

Pass `private: true` to any topic action to target the gitignored private store at `.codescout/private-memories/`. Private memories are never surfaced in system instructions and are not shared with teammates:

```json
{ "action": "write", "topic": "wip-notes", "content": "...", "private": true }
```

---

## Semantic store maintenance

A topic write embeds the topic into the semantic store, which is what `read` with `query` searches. The index coverage report lists a stored point whose topic file is gone (an orphan); `memory(action: "delete", topic: ...)` in the checkout that owns the point removes it. The `forget` action deletes one stored point by the UUID in its `id`. `forget` takes only that `id`; a point that does not exist is a no-op.

---

## Using Memory Effectively

### Storage layout

<!-- audit-doc-refs:ignore — illustrates the on-disk layout memory() writes at
     runtime. The example topic file exists only once a reader has written it. -->

Memories are stored as plain Markdown files in `.codescout/memories/` inside the project root. Each topic maps directly to a file path:

- `"architecture"` → `.codescout/memories/architecture.md`
- `"debugging/async-patterns"` → `.codescout/memories/debugging/async-patterns.md`

You can inspect or version-control these files like any other project file.

### Topic naming

Topics support path-like nesting with forward slashes:

| Category | Example topics |
|----------|---------------|
| Project conventions | `conventions/naming`, `conventions/error-handling`, `conventions/testing` |
| Architecture | `architecture`, `architecture/data-flow`, `architecture/module-boundaries` |
| Debugging notes | `debugging/async-patterns`, `debugging/known-issues` |
| Team preferences | `preferences/review-style`, `preferences/commit-format` |
| Onboarding summary | `onboarding` (written automatically by `codescout onboard`) |

### What to store

Good candidates:

- **Project conventions** — naming rules, code style decisions not captured by linting
- **Architectural decisions** — why a module is structured a particular way, trade-offs consciously made
- **Debugging insights** — root causes of tricky bugs, non-obvious component interactions
- **Gotchas** — behaviours that surprised you and would surprise the next agent too

Avoid storing things already obvious from reading the code, or things that change so frequently the memory would immediately go stale.

### Recommended workflow

1. Start a new session → call `onboarding` (lists available memories if already done)
2. Call `memory(action: "list")` to see what topics exist, or `memory(action: "read", query: ...)` when you do not know the name
3. Call `memory(action: "read", topic: ...)` for topics relevant to your current task
4. As you work, call `memory(action: "add", topic: ..., subject: ..., content: ...)` when you learn something worth remembering
5. If you correct an earlier misunderstanding, change the section with `memory(action: "edit", ...)`; rewrite the whole topic with `write` only when the topic is wrong as a whole

> **See also:** [Dashboard](../concepts/dashboard.md) — the Memories page lets
> you browse, create, and delete topics directly in a browser UI without writing
> tool calls.
