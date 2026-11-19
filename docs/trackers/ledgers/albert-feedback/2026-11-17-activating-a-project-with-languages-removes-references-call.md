---
kind: entry
status: known
title: Activating a project with languages [] removes references, call_graph and symbol_at for every caller
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: workspace(activate) and the tool list
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-011, reported 2026-11-17.

**Did:** With three subagents working on the home project and a main session on the same server, and later again with nothing else running: `workspace(action="activate", path="<repo>/tests/fixtures/rust-library")`, one or a few calls, then `workspace(action="activate", path="<repo>")`.

**Expected:** A read-only browse of a sibling project changes the default root, which the guide documents. It should not change which tools exist.

**Got:** The activation response for the fixture:

```
"project": "rust-library", "read_only": true, "languages": [],
"project_hints": {"primary_language": "rust", "manifest": "Cargo.toml", "entry_points": ["src/lib.rs"], …}
```

`languages` is empty although the project hints name Rust and a manifest. Right after, the Claude Code harness announced that the deferred tools `mcp__codescout__call_graph`, `mcp__codescout__references` and `mcp__codescout__symbol_at` were no longer available. After `activate` back to home it announced them available again.

**Repro:** 2/2. The announcement comes from the harness. Albert did not determine whether the server withdrew the tools from its list, or the harness reacted to a change in it. The tools were absent from the callable list while the fixture was active.

**Re-check 2026-11-17 (server build `325a43f86`): not reproduced.** Activating `tests/fixtures/rust-library` read-only answered `languages: ["rust"]`, not `[]`, so the trigger did not occur. Whether the tool list changed was not observed (no harness announcement was seen). The entry stays open: the `languages: []` case was not tried.

**Re-check 2026-11-17 (later, server build `325a43f86`): reproduces.** Activating a git worktree without a `.codescout/workspace.toml` answered `languages: []` (while its own `workspace` block listed the languages). The harness announced `references`, `call_graph` and `symbol_at` as unavailable, and announced them available again after the activation of the home project. The earlier "not reproduced" check used a fixture that detected `rust`; the empty list is the trigger. Filed as `docs/issues/archive/2026-11-17-activating-a-project-with-no-detected-languages-removes-references-call-graph-and-symbol-at.md`.

**Cost:** Every caller sharing the server loses the navigation tools mid-task, not only the caller who switched. The activation response does not mention it. Together with A-010 a caller has no clean way to peek at another project.

**Known?** No. Related guide text: `get_guide("workspace-state")` § Unpinned concurrent use is unsupported (covers the default root, not the tool list).

**Idea:** Derive `languages` from the manifest when detection finds none, and keep the tool list independent of the active project. If a tool must vanish, say so in the activation response and name which.
