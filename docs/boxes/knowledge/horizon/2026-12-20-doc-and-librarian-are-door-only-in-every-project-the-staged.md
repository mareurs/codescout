---
kind: entry
status: adopted
title: doc and librarian are door-only in every project; the staged removal of Project 2 ends
anchors:
- src/cli/call.rs#CALLABLE_TOOLS sha256:6db9d6680b0d2e758efd5e3789932b1dfe023a8192b0a0bb0c0d4405f7468340
closed: 2026-12-24
created: 2026-12-20
entry_kind: decision
log:
- '2026-12-20 open created codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-24 open -> adopted codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: 'operator, 2026-12-08: D4 of docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, built in 83e5e114a. Filed as a box entry on 2026-12-20 from that text.'
status_since: 2026-12-24
when: now
---

**Supersedes:** [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]]
**Supersedes:** [[2026-11-21-project-2-step-6-an-action-leaves-the-mcp-list-when-it-had]]

**Decision (operator, 2026-12-08):** `doc` and `librarian` leave MCP in every project, not only where `[librarian] doc_over_mcp = false`: the server does not register them as MCP tools at all. Their route is the door, `codescout call doc|librarian '<json>'` (`CALLABLE_TOOLS` in `src/cli/call.rs`), beside `codescout box` and `codescout py`. It is D4 of `docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md`, built in `83e5e114a`.

**Reason, from the plan:** a rare lifecycle operation (onboarding, indexing, ledger work) lives in the CLI, and an agent reaches it through `run_command`; frequent work stays in MCP tools.

**What it replaces.** The staged removal, [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]], and the rule of its step 6, [[2026-11-21-project-2-step-6-an-action-leaves-the-mcp-list-when-it-had]] (an action leaves the advertised list when it had at most 3 calls in 14 days). Steps 1 and 2 of the staged removal were built (`455ec3f7c`, `1ac4fdc95`). Step 6 was to pick the next actions to hide; the whole tool left the list instead, so no advertised list of `doc` actions is left for the rule to act on. `83e5e114a` deleted `src/librarian/advertised.rs` (the advertised-versus-callable split, with `DOC_HIDDEN`), which both entries were anchored on, and the `doc_over_mcp` key and capability.

**It reaches** the end state of the direction [[2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes]]: the whole `doc` tool is out of the MCP tool list.

**What the commit records:** `TOOL_SURFACE_CHAR_BUDGET` went from 40_993 to 24_359 (15 tools, measured). A `project.toml` that still sets `doc_over_mcp` loads and ignores the key. The `memory` box route still reaches `doc` in process. No alias shim: a call of the tool by its MCP name gets the unknown-tool error (plan, Global Constraints).

**Not carried over:** step 4 (a short form for `get`, `find`, `update` and `create`) and step 5 (the measurement without the builder sessions) of the staged removal. This entry does not say whether either is still wanted.

**Reversible:** neither the plan nor the commit says how it would be undone.

## Closed

Decision in force (`83e5e114a`, plan `docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md` D4): `doc` and `librarian` are door-only in every project. Of the two staged-removal items noted as not carried over, Stage 4's short CLI verbs (`codescout doc find|get|create|update|move|link|graph|state-at`) already shipped in `src/cli/doc.rs` (`docs/superpowers/specs/2026-11-21-door-verbs-short-form-design.md`), and Stage 5's pre-removal MCP baseline measurement is moot now that MCP registration is gone.
