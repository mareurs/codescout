---
kind: entry
status: open
title: A parameter that states what the agent believes the state is, changes nothing, and is refused when it is wrong
codescout: missing
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/publish_version, delete_artifact
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `shared_live`: "States who the artifact you are republishing is already shared with, and changes nothing … Rejected if it does not match the artifact's current value." `delete_artifact` `artifact_title`: "The user is shown it when asked to confirm, and the call is refused if it is not this artifact's title."

**Pattern:** a declared belief. The model must say what it thinks is true before a risky call; the server checks it. A wrong belief stops the call before it acts on the wrong target or the wrong audience.

**codescout:** missing. A grep of `src/tools`, `src/librarian/tools` and `src/cli/boxes` for a parameter that echoes a belief (`confirm`, `expected_title`, `refused if it is not`, `must match the current`) found only `doctor`'s boolean `confirm: true` in tests (`src/librarian/tools/doctor.rs:5141`), which states no belief about the target.
