# A-011 — activating a project whose `languages` is `[]` removes `references`, `call_graph` and `symbol_at` from the tool list of every caller

- **Kind:** bug
- **Severity:** med
- **Surface:** `workspace(action="activate")` / tool availability
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** with three subagents working on the home project and a main session on the same server, and later again with nothing else running: `workspace(action="activate", path="<repo>/tests/fixtures/rust-library")`, one or a few calls, then `workspace(action="activate", path="<repo>")`.

**Expected:** a read-only browse of a sibling project changes the default root, which the guide documents. It should not change which tools exist.

**Got:** the activation response for the fixture:

```
"project": "rust-library", "read_only": true, "languages": [],
"project_hints": {"primary_language": "rust", "manifest": "Cargo.toml", "entry_points": ["src/lib.rs"], …}
```

so `languages` is empty although the project hints name Rust and a manifest. Right after, the Claude Code harness announced that the deferred tools `mcp__codescout__call_graph`, `mcp__codescout__references` and `mcp__codescout__symbol_at` were no longer available. After `activate` back to home it announced them available again. This happened both times (once with subagents running, once alone).

**Repro:** 2/2, measured 2026-11-17. The announcement comes from the harness; whether the codescout server withdrew the tools from its list, or the harness reacted to a change in it, was not determined.

**Measured:** 2026-11-17: both activations, the announcements read; the tools were absent from the callable list while the fixture was active.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** every caller sharing the server loses the navigation tools mid-task, not only the one who switched. The activation response does not mention it. Together with A-010 (the home-root pin is ignored) a caller has no clean way to peek at another project.

**Known?** No. Related guide text: `get_guide("workspace-state")` § Unpinned concurrent use is unsupported (covers the default root, not the tool list).

**Idea:** derive `languages` from the manifest when detection finds none, and keep the tool list independent of the active project; if a tool must vanish, say so in the activation response and name which.
