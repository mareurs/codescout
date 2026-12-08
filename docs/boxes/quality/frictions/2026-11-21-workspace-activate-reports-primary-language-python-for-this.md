---
kind: entry
status: fixed-verified
title: '`workspace(activate)` reports `primary_language: python` for this Cargo project'
closed: 2026-12-08
created: 2026-11-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-12-08 inbox -> fixed-verified codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-12-08
tool: workspace
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**Call:** `workspace(action="activate", path="<project>")`, the first codescout call of the session.

**Result, the `project_hints` object:** `"primary_language": "python"`, `"manifest": "Cargo.toml"`, `"entry_points": ["src/main.rs", "src/lib.rs"]`, `"build_commands": ["cargo build", "cargo test", "cargo run"]`. The same response lists the workspace project `codescout` with languages `markdown, python, rust, bash`.

**Why it misleads:** the hint disagrees with itself. Three of its four fields say Rust. `CLAUDE.md` opens with "Rust MCP server". A fresh agent that trusts `primary_language` picks the Python navigation tips and the Python test runner first.

**Recovery:** none needed in this session, because `CLAUDE.md` was already in context. The cost falls on a session or a subagent that has only the activate response.

**Which admission rule:** the call succeeded but the output misled.

**Not verified:** how `primary_language` is computed (file count, line count or detection order). I read no code for it. `grep("primary_language")` over `docs/issues/*.md` and `docs/trackers/**/*.md` found 5 files; I read none of them, so an existing record of this is possible.

**Wanted:** `primary_language` agrees with the manifest it prints, or the field carries its basis (for example the counts per language).

## Closed

Verified 2026-12-08, twice (a subagent and this session): workspace(activate) on this Cargo project returns project_hints.primary_language "rust" and manifest "Cargo.toml". The fixing commit was not identified. Reopen with the failing output if it returns.
