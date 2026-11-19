---
id: 40a8ed2b60f03110
kind: bug
status: fixed
title: 'BUG: activating a project whose languages come back empty removes references, call_graph and symbol_at for the whole session'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- albert-feedback
- workspace
closed: 2026-11-18
opened: 2026-11-17
severity: medium
---

# BUG: activating a project whose languages come back empty removes references, call_graph and symbol_at for the whole session

## Summary

When `workspace(action="activate")` answers `languages: []`, the Claude Code harness announces that the deferred tools `references`, `call_graph` and `symbol_at` are no longer available. They return after the next activation that lists languages. Reported by Albert (finding A-011, batch `albert-feedback-2026-11-part2`, two runs on `afac1bb72`). Reproduced on build `325a43f86` on 2026-11-17 by activating a git worktree.

## Class fit

The activation response publishes `languages: []` for a project that is a git worktree of a repository with sources in six languages, while its own `workspace` block lists `markdown, python, rust, bash, typescript`. The same value is stated in two frames (the project's detected languages, and the workspace members' languages), and the tool list follows the first. That is a value correct in one frame published under a name that states another.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17:

```
workspace(action="activate", path="<repo>/.worktrees/albert-fixes-20261117", read_only=false)
-> "project": "albert-fixes-20261117", "languages": [], ... "workspace": [{"id": "albert-fixes-20261117", "languages": ["markdown","python","rust","bash","typescript"]}, ...]
harness: the deferred tools mcp__codescout__call_graph, mcp__codescout__references and mcp__codescout__symbol_at are no longer available

workspace(action="activate", path="<repo>")
-> "languages": ["bash","java","javascript","kotlin","markdown","python","rust","typescript"]
harness: the three tools are available again
```

Albert saw the same pair of announcements twice (with and without subagents) for a fixture activation that answered `languages: []`.

## Reproduction

1/1 on `325a43f86` with a worktree that has no `.codescout/workspace.toml` (the activation said "No .codescout/workspace.toml here (it is gitignored, so it does not travel into a worktree)"). A fixture activation on the same build, `tests/fixtures/rust-library`, answered `languages: ["rust"]` and no announcement was seen, so the trigger is the empty list and not the activation as such. Albert: 2/2 on `afac1bb72` with a fixture that answered `languages: []`.

Second reproduction, 2026-11-17 on build `60382d8d6`: after `/mcp` reconnected the server from a session whose working directory is a git worktree, `workspace(action="status")` answered `languages: []`, `workspace: null`, and the harness listed `references`, `call_graph` and `symbol_at` as no longer available, with no `activate` call in between. So a server that starts in such a directory has the problem from the start.

## Environment

Linux, Claude Code, server build `325a43f86`.

## Root cause

The server withdraws the tools, not the harness. `References`, `CallGraph` and `SymbolAt` declare `Availability::RequiresLsp`, and `CodeScoutServer::current_capabilities` (`src/server.rs`) sets `has_lsp` to "some language in `config.project.languages` has an LSP server config". `list_tools` hides the three tools when it is false. An empty list, or no active project, makes it false.

`config.project.languages` came only from `.codescout/project.toml`, which onboarding writes and git ignores, so it does not travel into a linked worktree. `ProjectConfig::load_with_global_base` loaded a project without that file, or with a file that had no `languages` key, with an empty list. The activation response still listed the languages of the same project under `workspace`, because discovery detects them from the files (`scan_languages_by_dominance`). Two frames, one value, and the tool list followed the empty one.

## Evidence

- The two announcements, 2026-11-17, after the worktree activation and after the return to home.
- Related guide text: `get_guide("workspace-state")` § Unpinned concurrent use is unsupported (covers the default root, not the tool list).
- Related: `docs/issues/2026-10-28-a-nested-git-repo-cannot-join-a-workspace-as-a-project-and-pinned-onboarding-mixes-in-the-home-workspace.md`.

## Hypotheses tried

None.

## Workarounds

None needed once the server runs a build with the fix. Before it: activate the home project again, and use `grep` and `symbols` in a worktree session.

## Resume

Done. `src/config/detected_languages.rs`: when the merged config has no `languages` key, `fill_absent_languages` fills it from the same bounded scan (depth 6, 1000 files) that discovery runs on every activation. A key that is present is never touched, so `languages = []` still switches the LSP tools off. The call sits in `ProjectConfig::load_with_global_base`, so every load path gets it (`Agent::new`, activation, members, `reload_config_from_disk`).

Verified live on a server built from `26a96f121` (2026-11-18): `workspace(activate)` on `.worktrees/albert-languages-20261118`, which has no `project.toml`, answered `languages: [markdown, python, rust, bash, typescript]` where the first reproduction answered `[]`. In that session `symbols` and `references` both answered on a file of the worktree.

Not verified: the harness announcement itself. No "no longer available" announcement was seen after the fix, which is an absence, not a reading of the server's tool list. Whether `symbols` returning `null` inside linked worktrees (seen earlier the same day) had this cause was not separated from the work another session does on LSP routing for worktrees (memory `lsp-worktree-routing-state-20261118`).

Not done: a test that activates a project and compares the advertised tool list before and after. A project with no source files still advertises no LSP tools, which is the `RequiresLsp` rule working as written.

## Fix provenance

- **SHA:** `26a96f121` (`experiments`)
- **patch-id:** `daa21c33c3a6`

## Tests added

`src/config/detected_languages.rs`: 6 tests through `ProjectConfig::load_with_global_base` with an empty global layer. Without a `project.toml`, and with one that has no `languages` key, the languages of the files are detected (RED before the fix). An explicit empty list stays empty, declared languages are kept and not merged with detection, a directory without sources has none, and a detected language has an LSP config.

## References

- Ledger entry `2026-11-17-activating-a-project-with-languages-removes-references-call` in `docs/trackers/ledgers/albert-feedback/`.
