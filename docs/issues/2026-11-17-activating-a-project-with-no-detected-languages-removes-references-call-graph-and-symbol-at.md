---
id: eebaaeb408a3cbfc
kind: bug
status: open
title: 'BUG: activating a project whose languages come back empty removes references, call_graph and symbol_at for the whole session'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- albert-feedback
- workspace
opened: 2026-11-17
severity: medium
unverified: The withdrawal of the tools was seen as harness announcements, not by reading the server's tool list. Whether the server or the harness removes them was not determined.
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

Not investigated. Whether the server withdraws the three tools from its tool list when the active project has no languages, or the harness reacts to another change, was not determined. Only the three LSP-backed tools vanish.

## Evidence

- The two announcements, 2026-11-17, after the worktree activation and after the return to home.
- Related guide text: `get_guide("workspace-state")` § Unpinned concurrent use is unsupported (covers the default root, not the tool list).
- Related: `docs/issues/2026-10-28-a-nested-git-repo-cannot-join-a-workspace-as-a-project-and-pinned-onboarding-mixes-in-the-home-workspace.md`.

## Hypotheses tried

None.

## Workarounds

Activate the home project again; the tools return. In a worktree session, use `grep` and `symbols` in place of `references`.

## Resume

Derive `languages` from the workspace members, or from the manifest, when detection finds none. Keep the tool list independent of the active project; if a tool must vanish, name it in the activation response. Add a test that activates a project with no detected languages and compares the tool list before and after.

## References

- Ledger entry `2026-11-17-activating-a-project-with-languages-removes-references-call` in `docs/trackers/ledgers/albert-feedback/`.
