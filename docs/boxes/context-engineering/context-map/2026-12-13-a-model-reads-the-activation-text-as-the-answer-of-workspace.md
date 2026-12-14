---
kind: entry
status: current
title: A model reads the activation text, as the answer of workspace(action="activate")
anchors:
- src/tools/config/activation_text.rs#activation_text sha256:8b36a6afbce507e102bd9a374d1c1d706b5940e47a312a754a684b47b86695d6
- src/tools/config/activation_text.rs#ACTIVATION_HEAD sha256:15acca90080756eabae93a18c3427fec500973778fe018072ba620b9e77e4c66
- src/tools/config/activation_text.rs#KNOWN sha256:a1368be76d0e7af6c78c03b40bd3d1b83534b51e2e3987a26c058ca6f62e0cc3
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model that activates a project
ships: all
status_since: 2026-12-13
---

**When:** the answer to every `workspace(action="activate")` call: the tool's text form is `activation_text(result)` for a result that holds `moved` (`src/tools/config/mod.rs`).
**Fed by:** the activation result value (project, root, `moved`, languages, index state, workspace projects, memories, worktree, security profile, hints). A key that `activation_text` does not render is written as `key: <json>` (`src/tools/config/activation_text.rs`), so a new field cannot vanish. The server finds an activation by its first word, `ACTIVATION_HEAD`, so that the `## Project Status (details)` block does not repeat what the answer holds ([[2026-12-13-every-mcp-client-reads-the-project-status-in-the]]).
**Holds / Must not hold:** holds one line for what moved and the project, then one line each for warnings (`⚠`), the index, projects, languages, memories, security profile, libraries, onboarding hints and the worktree. Must not list the memories of the project the server started with: the SessionStart hook did. Must not render the JSON syntax: it was about half of the response and no program parses it.
