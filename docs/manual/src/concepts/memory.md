# Memory

Memory gives codescout persistent, project-scoped storage that outlives any
single conversation. Notes written in one session are available in every future
session — the agent accumulates knowledge about a codebase over time rather than
rediscovering the same things repeatedly.

## The Problem It Solves

Without persistent memory, every new session starts from scratch. The agent has
to re-read CLAUDE.md, re-run onboarding, and re-discover facts it already knew:
which module handles authentication, where the main entry point is, what
convention the project uses for error types. This re-discovery burns time and
context window on every session.

With memory, the agent writes a note the first time it discovers something
non-obvious. Every subsequent session reads that note immediately and skips the
rediscovery entirely.

## Storage Layout

Memories are plain Markdown files in `.codescout/memories/`:

```
.codescout/memories/
  architecture.md
  conventions/
    error-handling.md
    naming.md
  debugging/
    lsp-timeouts.md
```

Topics with forward slashes map to subdirectories. You can version-control
memory files alongside code, or keep them local.

## Staleness and Anchors

A memory can go stale silently: the code it describes changes, but the note
sitting in `.codescout/memories/` still reads as current. Codescout tracks this
by **anchoring** a memory topic to the source files it names — each anchored
path and a content hash live in a `<topic>.anchors.toml` sidecar next to the
memory file. `workspace(action: "status")` reports every topic's staleness by
re-hashing its anchors: **fresh** (all anchored files unchanged), **stale**
(an anchored file changed or was deleted since the memory was last written),
or **untracked** (no sidecar exists yet, e.g. a memory written before anchors
existed).

A stale topic isn't automatically wrong — the anchored file may have changed
in a way that doesn't affect the fact the memory records. That's why there are
two ways to clear it: `reviewed` re-hashes without touching content,
for a reviewed-and-still-accurate memory; `add`, `edit` and `write` change the
content and re-anchor it, for a memory that needs updating (`add` and `edit`
re-anchor the section they change; `write` re-anchors the whole topic). See
[Memory Tools](../tools/memory.md) for the full `reviewed` procedure — it isn't
repeated here.

## Typical Workflow

At the start of a session:
1. Call `onboarding` — it lists existing memories and skips heavy discovery if
   memories are already written
2. Call `memory(action: "read", topic: ...)` for topics relevant to the current task,
   or `memory(action: "read", query: ...)` when you do not know the topic name

During a session:
3. Call `memory(action: "add", topic: ..., subject: ..., content: ...)` when you discover something worth
   remembering — a naming convention, an architectural decision, a gotcha

At the end of a session:
4. Call `memory(action: "edit", ...)` to correct a section if your understanding changed

## What Makes a Good Memory Entry

Good candidates:
- **Architectural decisions** — why a module is structured a certain way
- **Naming conventions** — patterns used throughout the codebase that aren't
  obvious from reading one file
- **Debugging insights** — root causes of tricky issues, non-obvious interactions
- **Entry points** — which file/function to start from for a given concern
- **Gotchas** — behaviours that surprised you and would surprise the next session

Avoid:
- Things obvious from reading the code
- Things that change so frequently the memory goes stale immediately
- Duplicating information already in CLAUDE.md

## Onboarding Integration

The `onboarding` tool automatically writes a summary entry under the topic
`"onboarding"`. This entry contains language detection results, detected entry
points, and a system prompt draft for the routing plugin. You do not need to
write it manually.

## Further Reading

- [Memory Tools](../tools/memory.md) — full reference for `memory(action: "read/list/add/edit/now/close/drop/write/delete/reviewed")`
- [Dashboard](dashboard.md) — the Memories page lets you browse and edit topics
  in a browser UI
- [Workflow & Config Tools](../tools/workflow-and-config.md) — `onboarding`
  integrates with memory at session start
