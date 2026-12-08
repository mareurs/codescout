---
kind: entry
status: fixed
title: '`scope="umbrella"` refuses a project that declares its umbrella only in its own `.codescout/workspace.toml`, on the server as well as in the CLI'
closed: 2026-12-08
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-08 landed -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: medium
status_since: 2026-12-08
---

## Summary
The server names a project's umbrella from the project's own `.codescout/workspace.toml` first and the global registry second (`current_project.umbrella`), but the lookup that turns that name into members (`umbrella_of`) reads the global registry only. A project that declares its umbrella only in its own file therefore has an umbrella name and no umbrella: `doc find --scope umbrella` (and every other call at scope `umbrella` or `all` that reads the members) is refused with "umbrella `local` not found". The CLI never gets as far: it reads umbrellas from the global registry only, so its `current_project` has no umbrella and the refusal is "scope=umbrella but no umbrella declared". Found in the whole-branch review of plan E4c-1; the E4c-1 manual first described the server as able to serve such an umbrella, which is false.

## Symptom (Effect)
On the server (an MCP `doc` call), for a project whose only umbrella is declared in `<project>/.codescout/workspace.toml`:

```
umbrella `local` not found
```

In the CLI, for the same project:

```
scope=umbrella but no umbrella declared for <project path>. Add a [[umbrella]] block to workspace.toml or use scope=repo|all.
```

(the second text is pinned by `tests/cli_doc.rs::cli_ignores_a_project_local_umbrella_and_refuses_scope_umbrella`.)

## Reproduction
Commit `7f682eb63` on `feat/e4c-consumers-20261119`. In a git repository with the `.gitignore` line `/.codescout/derived.db*` committed, write `.codescout/workspace.toml`:

```
[[umbrella]]
name = "local"
members = ["<the repository's own path>"]
```

with an empty global `workspace.toml`, activate the project on the server and call `doc(action="find", scope="umbrella")`. The throwaway test under Root cause does the same without a server.

## Environment
Linux 7.2 zen, rustc 1.99.1, codescout 0.15.0, branch `feat/e4c-consumers-20261119` at `7f682eb63`. The call with the derived read on and off gives the same text (measured, Root cause).

## Root cause
Mechanism: `LibrarianAdapter::derive_ctx` builds the project's `CurrentProject` with `umbrella = resolve_umbrella(root, &project_local, &self.ctx.workspace.umbrellas)`, where `project_local` is `load_project_umbrellas(&abs_path)` (`src/librarian/adapter.rs:688-697`; `resolve_umbrella` at `src/librarian/current_project.rs:86-92` prefers the project-local list). The result is only the umbrella's NAME. The context it builds carries the boot `workspace` unchanged (`workspace: Arc::clone(&self.ctx.workspace)`, `src/librarian/adapter.rs:715`), and that value is the machine's global file (`load_workspace_config`, `src/librarian/mod.rs:374`, called at `:410`). `umbrella_of` (`src/librarian/tools/scope.rs:159-180`) then looks the name up in `ws.umbrellas` only (`:167-173`), and both of its callers pass that global config: `apply_scope` (`scope.rs:231`) and `members_of` (`scope.rs:370`). A name that only the project file declares is not in `ws.umbrellas`, so the lookup fails with "umbrella `<name>` not found".

The CLI differs: its `current_project` comes from `current_project::resolve(&cwd, &ws_arc)` (`src/librarian/mod.rs:451`), which looks the name up in the global registry only (`lookup_umbrella`, `src/librarian/current_project.rs:65-67`), so `cp.umbrella` is `None` and `umbrella_of` refuses at its first statement. That is pinned by `a_project_local_umbrella_is_the_servers_and_not_the_clis` (`src/librarian/adapter.rs`) and is a property of the CLI, not the cause of this bug; the pin says only that the two doors differ about the name. This bug says neither door can serve the umbrella.

measured 2026-11-20: a throwaway test (not committed) in `src/librarian/adapter.rs` built a `LibrarianAdapter` over a context with an empty global registry, activated an opted-in repository whose `.codescout/workspace.toml` declares umbrella `local` with the repository as its member, and ran `adapter.call(json!({"action": "find", "scope": "umbrella"}), &ctx)` with and without `with_derived_reads()`. `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib throwaway_local_only_umbrella -- --nocapture` printed:

```
THROWAWAY derived=false: umbrella `local` not found
THROWAWAY derived=true: umbrella `local` not found
```

## Evidence
The command and its output are in Root cause. The precondition, that the server does resolve the name `local` for this project, is the first assertion of `a_project_local_umbrella_is_the_servers_and_not_the_clis`.

## Hypotheses tried
1. **Hypothesis:** the server serves a project-local umbrella and only the CLI does not. **Test:** the throwaway call above. **Verdict:** rejected; the server refuses it too, with a different text.

## Fix
Server half landed in `88d02e763`: `derive_ctx` gives the call a workspace whose umbrellas are the project-local ones first, then the global ones; test `a_project_local_umbrella_is_served_at_scope_umbrella` (`src/librarian/adapter.rs`) failed before the change with "umbrella `local` not found" and passes after it. The manual says it. The CLI half landed in the next commit: `workspace_with_project_umbrellas` (`src/librarian/current_project.rs`) builds the workspace of both doors, and `tests/cli_doc.rs::cli_serves_a_project_local_umbrella_at_scope_umbrella` pins the CLI. One edge stays: a global and a project-local umbrella with one name, where only the global one holds the project, resolves the name from the global one and finds the project-local one by that name.

History: not started, and not part of E4c-1 (the plan forbids touching `umbrella_of`). Either the context carries the umbrella list `resolve_umbrella` chose from (project-local first), so `umbrella_of` finds it, or `CurrentProject` carries the resolved `Umbrella` and `umbrella_of` reads it from there. The CLI then needs the same project-local read before it can serve the umbrella. A ruling on whether a project-local umbrella is a supported feature comes first: `load_project_umbrellas` and its tests say it is.

## Tests added
None. The pins that describe today's behaviour are `a_project_local_umbrella_is_the_servers_and_not_the_clis` (`src/librarian/adapter.rs`) and `cli_ignores_a_project_local_umbrella_and_refuses_scope_umbrella` (`tests/cli_doc.rs`); both say the CLI reads the global registry only. A regression test for this bug would call `find` at scope `umbrella` through `LibrarianAdapter::call` on a project-local-only umbrella and expect members.

## Workarounds
Declare the umbrella in the global registry (`~/.config/librarian/workspace.toml`, or the file `LIBRARIAN_WORKSPACE` names), or use scope `repo`.

## Resume
Rule on whether a project-local umbrella is supported. If yes, make `umbrella_of` (`src/librarian/tools/scope.rs`) read the umbrellas that `resolve_umbrella` (`src/librarian/current_project.rs`) read, add the throwaway call above as a test, and let the CLI read the project's file too. Then change the manual bullet "Umbrellas" in `docs/manual/src/concepts/artifact-cutover.md` (section "The CLI and `rel_path`") and the two pins above.

## References
- `src/librarian/adapter.rs:688-697`, `:715`, `src/librarian/current_project.rs:86-92`, `src/librarian/tools/scope.rs:159-180`, `:231`, `:370`, `src/librarian/mod.rs:374`, `:410`.
- `docs/manual/src/concepts/artifact-cutover.md`, section "The CLI and `rel_path`".
- Whole-branch review of E4c-1, `.superpowers/sdd/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli/final-fix-wave-findings.md` (I2).

## Closed

Verified 2026-12-08: both halves are in HEAD. The server test a_project_local_umbrella_is_served_at_scope_umbrella and the CLI test cli_serves_a_project_local_umbrella_at_scope_umbrella (tests/cli_doc.rs) pass. The Resume and "Tests added: None" text above is stale.
