# `codescout call` runs server tools: a second registry, first name `search_by_description`

Date: 2026-12-14. Status: approved by the operator (through Broca, code af5a4ea1) on 2026-12-14. Branch `feat/call-server-tools`.

## Intent and why

A script or an agent cannot run a semantic search through `codescout call`. `codescout call search_by_description '{...}'` answers "`search_by_description` is not callable through `codescout call`; callable tools: doc, librarian". The refusal names no fix.

The cost is real. The session kat:3386633 (self-report, 2026-12-14) wrote a JSON-RPC client over `codescout start` to reach the tool. A result over about 9 KB came back as a `{output_id, summary, hint}` envelope, and its first run read that as a miss (5/18). The friction `2026-12-14-box-find-meaning-ranks-0-entries-for-a-query-that-matches-an` holds the cost.

The operator says the MCP tools will move to the CLI. Plan `2026-12-08-four-mcp-tools-leave-the-surface` moved `doc` and `librarian` through this door (D4) and kept `search_by_description` on MCP for a re-measure in 30 days (D6, about 2027-01-07). This change makes the door ready for the next tool, and does not remove any MCP tool.

## Goals

- `codescout call search_by_description '{...}'` prints the tool's whole JSON on stdout and exits 0.
- A failure prints `{"ok":false,"error":…}` and exits 1, as the door does today.
- The call writes one usage row, `call:search_by_description`, as `doc` does since 2026-11-19 (horizon entry `2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first`).
- `--schema` and `help` show the tool's schema.
- The refusal of an unknown tool lists the callable tools of both families.

## Non-goals

- Removing `search_by_description` from MCP (plan D6 owns it).
- Write tools through the door. The write gate (`check_tool_access`, `src/util/path_security.rs:1374`) runs in the server dispatcher, which the door does not use. A write tool needs its own design.
- `box find --meaning` with no key across all boxes. That is a separate change.

## Anti-goals

- A second output contract: one JSON value on stdout, as today.
- A `@tool_*` handle in a one-shot process: the buffer dies with the process.
- A new verb beside the door (IRON LAW 1: one method for one job).

## Constraints, as read in the code

- `SemanticSearch` implements `crate::tools::Tool` and takes `crate::tools::ToolContext` (`src/tools/semantic/semantic_search.rs:647`). The door runs `crate::librarian::tools::Tool` on `librarian::tools::ToolContext`, and `registered_tool` searches only `all_tools()`, which holds two names (`src/cli/call.rs:395`, `src/librarian/tools/mod.rs:1092`). Adding a name to `CALLABLE_TOOLS` is not enough.
- `server_tool_ctx(root)` (`src/cli/tool_ctx.rs:8`) builds the server's context for a project. `index`, `onboard` and `concept_replay` already use it.
- `SemanticSearch::call` reads only `ctx.progress`, an `Option`. It does not use the output buffer, the guide ledger or the section coverage. The server dispatcher buffers a large result, and the door must not.
- `integration/semantic-search-startup` edits `src/tools/semantic/semantic_search.rs`. This change only calls the tool.

## Approaches

- **A. A second registry in the door** (chosen). `SERVER_CALLABLE: &[&str]` holds one name. The door runs the tool on `server_tool_ctx` and prints the whole JSON. Cost: the door's contract grows (usage row, `help`, `--schema`, guide) for a second family.
- **B. A new verb `codescout search`.** Short for an agent. Rejected: it adds a surface beside the generic door, against IRON LAW 1, and the move of the other tools would need a verb each.
- **C. Only a hint in the refusal** that names `doc find` with `semantic`. Cheapest. Rejected as the whole answer: it covers docs and boxes, not code. The refusal still lists both families.

IRON LAW cost of A: none for the agent, who sees one door. The builder holds two registries behind it.

## Decisions

1. A name joins `SERVER_CALLABLE` only after someone checks that the tool runs on `server_tool_ctx` and that it needs no dispatcher service. This is the rule `CALLABLE_TOOLS` states today.
2. Only read tools join. A write tool waits for its own design.
3. The door prints the whole result. `limit` in the tool's own input bounds the size.

## Left to the builder (not yet read)

- Where the server's tool list lives, so the door finds `search_by_description` by name.
- How the usage row is written for a tool of the second family (`usage::door::record_call` takes the librarian types today).
- The cost of `Agent::new` and `LspManager::new_arc` in a one-shot process, measured.
- A test fixture: a project with and without an index, to pin the success path and the "never indexed" answer.
