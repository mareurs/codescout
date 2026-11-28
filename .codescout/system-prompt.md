# codescout — Code Explorer Guidance

## Entry Points

- `src/server.rs::CodeScoutServer::from_parts` — tool registry; start here for tool inventory
- `src/tools/core/types.rs` — `Tool` trait, `ToolContext`; read before adding/modifying a tool
- `src/tools/mod.rs` — the LIVE module index; `src/tools/` is grouped (`symbol/`, `semantic/`, `markdown/`, `memory/`, `config/`, `edit_file/`, `run_command/`), not flat
- `src/agent/mod.rs::Agent::new` — project activation and workspace discovery
- `src/librarian/tools/` — one file per doc verb: `find.rs`, `get.rs`, `update.rs`, `event_create.rs`, `augment.rs`, `doctor.rs`; `artifact.rs` dispatches them; `src/librarian/advertised.rs` decides which actions `tools/list` shows
- `crates/codescout-embed/src/lib.rs` — embedding factory + chunk-size formula

## Key Abstractions

- `Tool` + `ToolContext` (`src/tools/core/`) — every tool implements `call()`; `call_content()` is the MCP entry point
- `OutputGuard` (`src/tools/output.rs`) — exploring/focused two-mode progressive disclosure
- `RecoverableError` (`src/tools/core/`) — `isError: false`; sibling parallel calls survive
- `Agent` / `ActiveProject` (`src/agent/mod.rs`) — project state; tools access via `ctx.agent.with_project()`
- `CodeScoutServer` (`src/server.rs`) — MCP `ServerHandler`; every call flows through `call_tool_inner()`

## Search Tips

- Good queries: "OutputGuard cap_items", "route_tool_error", "RecoverableError", "chunk_size_for_model"
- Avoid: "tool", "error", "file" — too broad
- Locate by name, not by path: `symbols(name=X)` finds a symbol wherever it lives
- Fixture projects (`tests/fixtures/*`) have no semantic index — use `grep`/`symbols(path=...)` there instead

## Navigation Strategy

1. Know the name → `symbols(name=X)`, then `symbols(name="Container/member", include_body=true)` for the body (the `/` makes it an exact name-path; `exact=true` forces one on a bare name)
2. Unsure where to look or stuck → `search_by_description(query)` with a short description. Verify the best match. For exact text, use `grep(pattern, glob=...)`.
3. Who calls it → `references(symbol, path)`, never `grep`
4. Before any structural edit → `call_graph(symbol, path, direction="callers")` for blast radius; `direction="callees"` to trace flow
5. Bug work → `codescout box bugs` (the open view and how to add one), then `codescout box bugs find "<words>"` before filing a new one. Bugs filed before 2026-11-22 are files in `docs/issues/`: `codescout call doc '{"action":"find","kind":"bug","filter":{"status":{"in":["open","taken","investigating","zombie"]}}}'` lists them and does not list the box
6. Markdown → `read_file` (heading-addressed) / `edit_file` (heading+action); a librarian-managed tracker needs `codescout call doc` with `{"action":"update","id":…,"patch":{"body_edits":[…]}}` instead

## Project Rules

- Run `./scripts/gate.sh`: Python lane, `./bundled/fmt-mine.sh`, clippy, `cargo nextest run --workspace --no-default-features` (lean), `cargo nextest run --workspace` (default), each followed by `cargo test --workspace --doc`, in a leased `target/`. Linked worktree: targeted tests per commit, the gate once at integration. Detail: memory `development-commands`
- For three or more dependent `doc` calls or to filter rows, run a script with `codescout py - <<'EOF' … EOF` and import `doc` with `from codescout import doc`. Use `codescout py --help` for setup. In Python, use the built-in help on `doc` to list methods.
- `doc` and `librarian` are not in `tools/list` in this project (`[librarian] doc_over_mcp = false`). Every `doc(action=...)` or `librarian(action=...)` in a guide or memory is the same JSON through the shell: `codescout call doc '<json>'` or `codescout call librarian '<json>'` (inline JSON or `@file`; a markdown body goes raw after it with `--text body - <<'EOF'` … `EOF`, a quoted heredoc). `codescout call doc help [<action>]` lists the actions or one action's fields. The get, find, create and update actions also have a short form: `codescout doc get <id> --heading "## A"`. Change the advertised action set in `advertised.rs`, not in the callable schema
- Keep write-tool responses compact: acknowledgements or operation metadata, without echoing file contents
- When a codescout tool, verb or hook costs you calls, file it with `codescout box frictions note --title "..." --tool <name>`: it attaches the failed calls of your session. `codescout box frictions recent` lists them first. Every box has the core verbs `add|check|close|decisions|edit|end|find|help|list|now|promote|reaffirm|show|supersede|timeline`: `codescout box help` prints the card, and `codescout box <box>/<collection>` prints the rest (declarations, own verbs, hot view, rules)
- At the end of a session, file each open item that no box takes with `codescout box add`; it goes to the root ledger (`codescout box runtime/runtime`). Give it a topic: `codescout box add '{"title":"...","kind":"note","body":"...","fields":{"topics":["<topic>"]}}'`. `codescout box` shows what is open
- `codescout box check` reports box candidates (a topic that at least candidate_min open root-ledger entries hold) and prints how to grow or reject one
- `RecoverableError` for expected failures, `anyhow::bail!` for genuine bugs
- Tool rename/addition touches FOUR prompt surfaces (two `source.md` slices, `builders.rs`, this file); bump `ONBOARDING_VERSION` for the `onboarding_prompt` slice or `builders.rs`, never for the server-instructions slice
- To work in another project, pass workspace=<absolute root> on each call: activating replaces the active project for every caller on this server. If you did activate, activate home again before the turn ends
- Cite a fix by SHA **and** patch-id — `experiments` is rebased routinely and the SHA alone dies
