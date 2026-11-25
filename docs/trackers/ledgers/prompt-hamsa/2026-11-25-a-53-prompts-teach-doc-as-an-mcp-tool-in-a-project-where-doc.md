---
kind: entry
status: open
title: 'A-53: Prompts teach doc(...) as an MCP tool in a project where doc is not advertised (doc_over_mcp = false)'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-53
**Date:** 2026-11-20
**Artifact:** `src/prompts/guides/*.md`, `src/prompts/source.md` and `.codescout/system-prompt.md` against `.codescout/project.toml:17` (`doc_over_mcp = false`)
**Gap:** Since 744c9a513 a project with doc_over_mcp = false does not advertise doc in list_tools (default true). The commit changes no prompt text: the guides still teach doc(...) as a tool call (61 pattern matches in the guides, 2 in source.md), and the bootstrap guide injected after the restart said doc(action="find", ...) in a session that could not make that call
**Move:** None yet; a structure decision. Candidates: render guide text by project capability, teach one door form that works in both states, or leave the default case
**Prediction:** A move that makes the guide text match the advertised tools lowers the share of failed or misrouted doc calls in this repository. Falsified if the share is unchanged, at N >= 10 sessions
**Confidence:** medium that the mismatch exists (counts and config verified); whether agents fail is unmeasured (N=0)

## A-53 — Prompts teach doc(...) as an MCP tool in a project where doc is not advertised (doc_over_mcp = false)

**Valid:** dated 2026-11-20

**Symptom:** after the user rebuilt and reconnected, `mcp__codescout__doc` was no longer in the session's tool list. The bootstrap guide injected at the next activation still said: `doc(action="find", kind="bug", ...)`.

**Verified at the bytes:**

1. `.codescout/project.toml:17` sets `doc_over_mcp = false`. The default is `true` (`src/config/project.rs:628`), so every other project still advertises `doc`.
2. `git show 744c9a513` changes the advertised list only: `ToolCapabilities.doc_over_mcp`, `Availability::RequiresDocOverMcp`, read through `with_project` for the session-default project. No file under `src/prompts` changed. `grep doc_over_mcp src` finds 38 matches in 6 files, none under `src/prompts`.
3. The pattern `doc(action` or `-> doc` matches 61 times in `src/prompts/guides/*.md` (`librarian.md` 36, `tracker-conventions.md` 16, `librarian-runtime.md` 5, four other guides 4) and 2 times in `src/prompts/source.md`. Each match was not read; the count is of the pattern.
4. The door `codescout call doc '<json>'` still runs the same code (commit message of `744c9a513`).

**Read-as-stranger gap:** the guides are served to every repository and name `doc(...)` as a tool call. In a repository with `doc_over_mcp = false` the reader cannot make that call as written. The same sentence is right in one project and wrong in another.

**Move:** none taken. This is a structure decision. Candidates: (1) render the guide text from the project capability when `get_guide` serves it; it is not verified that `get_guide` can read the project config; (2) teach one form that works in both states, `codescout call doc '<json>'`, at the cost of one `run_command` per call where `doc` is on MCP; (3) leave the guides for the default case and accept the mismatch here.

**Eval status:** absent (N=0). Whether agents fail or reroute is not measured. The residuals entry on failed calls per hidden `doc` action measures a related population.

**Not verified:** whether another mechanism adapts guide text by `advertised.rs` or by hints; only `doc_over_mcp` was searched.

**Measurement baseline (2026-11-20 15:53 UTC, `usage.db`):** the only binary with `doc_over_mcp = false` in force is `744c9a513`. It has 30 rows, 1 of them `doc`-related: the `A-53` write through the door (`call:doc`, success), made by the session that wrote this audit. That is no evidence about other agents: one session, three minutes, and it already knew the door. The other binaries seen in the last two days still advertise `doc`.

**Close the question when:** at least 5 distinct sessions ran on binaries that carry `744c9a513`, and at least one of them had no part in this audit. Then run:

```
sqlite3 -readonly .codescout/usage.db "select codescout_sha, tool_name, outcome, count(*) n, count(distinct cc_session_id) sessions from tool_calls where called_at > '<first row of 744c9a513>' and tool_name like '%doc%' group by 1,2,3;"
```

**Limit of that query:** `usage.db` records calls that were made. An agent that read `doc(...)` in a guide and gave up leaves no row, so an absence of `doc` rows does not show that the guides worked. Closing the question also needs a read of those sessions' transcripts (the `claude-traces` skill) for a doc task that was dropped or rerouted.

**Outcome:** empty.
