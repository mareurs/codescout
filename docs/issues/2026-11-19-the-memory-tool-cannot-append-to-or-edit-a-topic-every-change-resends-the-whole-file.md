---
id: f13f92d6ec714e8b
kind: bug
status: open
title: 'The `memory` tool cannot append to or edit a topic: every change resends the whole file, and the cheaper route is shown only in a refusal'
owners:
- marius
tags:
- cluster/unclassified
opened: 2026-11-19
severity: high
unverified: 'Not established: whether edit_file behaves the same on nested topics and on the private store; how many tokens one rewrite costs (only bytes and changed lines were measured); whether the anchor behaviour read from the code (see Evidence) holds in a live run.'
---

# BUG: the `memory` tool cannot append to or edit a topic: every change resends the whole file, and the cheaper route is shown only in a refusal

## Summary

A topic memory (`memory(action="write")`) can only be replaced as a whole. There is no append, no edit of one section, no delete of one section. To add ten facts to a 64-line topic an agent reads the 15 KB topic and writes the 15 KB back. The operator calls this a serious friction ("to rewrite the whole memory to change something is madness") and asks for a simpler memory surface with `add`, `delete` and the like.

The tool's own refusal text names a cheaper route (`edit_file` with a heading on the file under `.codescout/memories/`), but only after a write that shrinks the topic. A rewrite that grows it never sees that text. So the route exists and is not discoverable from the tool.

## Class fit

Unclassified: the roster `docs/trackers/issue-clusters.md` was not walked for this file.

## Symptom (Effect)

- Adding or correcting a few lines in a topic costs a read of the whole topic plus a write of the whole topic.
- A partial `write` is data loss. It happened once before: two new sections written to a 17-section memory deleted the other fifteen and returned `{"status":"ok"}` (`docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md`). The shrink guard that followed stops a write that cuts more than half of the topic; it does not make a partial write possible.
- Rewriting from the text in the agent's context risks dropping lines the agent no longer holds verbatim. No loss was found in the two rewrites checked below; the risk is structural, not an observed incident.

## Reproduction

Measured 2026-11-19 on the topic `research/python-script-runner-state-20261117`:

- Size: 64 lines, 15417 bytes. Nine commits touch it: one on 2026-11-17, five on 2026-11-18, three on 2026-11-19.
- The last two updates (`cf1a5c402`, `e19399413`) changed 30 and 32 lines of 64 (18 insertions with 12 and 14 deletions), and each sent the whole topic through `memory(write)`.
- A probe on a scratch topic: `memory(write)` of a three-section topic, then `edit_file(action="insert_after", heading="## A", path=".codescout/memories/<topic>.md")`. The new section landed after `## A`, and `memory(read)` showed it with the other sections untouched. The scratch topic was deleted afterwards.

## Environment

`experiments` at `4a0de3a55`, 2026-11-19. Tool schema read from the live `memory` tool and from `src/tools/memory/mod.rs`.

## Root cause

- `src/tools/memory/mod.rs:1081`: the `action` enum of `memory` is `read`, `write`, `list`, `delete`, `remember`, `recall`, `forget`, `refresh_anchors`. No action changes part of a topic.
- `src/tools/memory/mod.rs:1123`: the `write` arm replaces the topic. The refusal text at `:174-180` says so: `memory(action="write") REPLACES the topic wholesale — it does not append`.
- `src/tools/memory/mod.rs:882-911` and `:1088-1091`: `read` takes `sections` and returns only those. A read of one part exists; a write of one part does not.
- Two systems share one tool: topic files (`read`, `write`, `list`, `delete`, `refresh_anchors`) and semantic points (`remember`, `recall`, `forget`). Only the second adds one item at a time.

## Evidence

The measurements above; the code lines above, read on 2026-11-19; the probe above. The incident of 2026-08-28 is the archived bug named in Symptom.

Measured 2026-11-19 (`scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`, main checkout): the `memory` tool takes 2206 of 57443 characters (185 description, 2021 schema), 3.8% of the surface. Headroom is 131. `doc` takes 19601 and `librarian` 10178. So `memory` is small, and one added action costs a share of the 131 characters that remain.

Read from the code, not run: the anchor sidecar (`<topic>.anchors.toml`) holds hashes of the code paths the topic names, not of the topic text. `update_anchors_on_write` (`src/memory/anchors.rs:367`) seeds it from the paths in the content on `write` and merges with the existing anchors. `refresh_anchors` only re-hashes the anchors that exist (`:400`). So an `edit_file` edit cannot make the sidecar stale by changing text. It can add a path reference that no anchor tracks until a later `write`.

## Hypotheses tried

1. The shrink guard is the fix for this. Rejected: it removes the silent data loss and leaves the surface as it was. Its refusal text still tells the caller to "read the topic first and write the whole document back with your edit folded in".
2. `edit_file` is blocked on memory files. Rejected by the probe: it works.

## Fix

Not started, and not designed here: the operator asked for the friction to be recorded. The proposal is `docs/trackers/capability-proposals.md` `CAP-14`. Facts a design must start from:

- A heading-addressed edit engine already exists and is used on these very files by `edit_file` and by `doc(update)` `body_edits` (`src/tools/markdown/edit_markdown.rs`). A memory verb that reuses it adds no new grammar.
- The MCP tool surface is budget-bound (57444 of 57574 characters at `43b818729`, headroom 130). Adding actions to `memory` costs surface; the operator also asks for a simpler surface. How much of the budget `memory` takes is not measured.
- Whether an edit through `edit_file` needs `refresh_anchors` afterwards is not established (see `unverified`).

## Tests added

None. The bug is open.

## Workarounds

Edit the file directly with `edit_file`, addressed by heading: `edit_file(path=".codescout/memories/<topic>.md", heading="## Section", action="insert_after" | "edit" | "replace" | "remove", ...)`. Pin `workspace=` when a worktree is active. Do not use `memory(write)` for a partial change.

## Resume

Start from `CAP-14`. The first concrete step is to measure the schema share of `memory` in the tool surface (`scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`), then to read `src/tools/markdown/edit_markdown.rs` to see whether the memory tool can call it. The red test for any verb: a call that adds a section to a ten-section topic and leaves the other sections byte-identical. Architecture of the new surface goes through `buddy:architecture-snow-lion` before any code.

## References

- `docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md`
- `docs/trackers/capability-proposals.md` `CAP-11` (a doctor check that reconciles memory files with memory points) and `CAP-14`.
