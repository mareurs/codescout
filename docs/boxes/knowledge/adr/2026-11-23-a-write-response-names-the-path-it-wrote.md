---
kind: entry
status: accepted
title: A write response names the path it wrote
anchors:
- src/tools/core/types.rs#annotate_write_path sha256:3d07145a710bb4c5d6ea505b3e14258a2584559c5a29a00b723646d99373dd10
- src/librarian/tools/write_target.rs#name_answer sha256:844bb9b769cdf16b2d3635b34ea771cce27072095562daeb2548270fa7f95ea6
- src/librarian/tools/append_entry_derived.rs#name_ledger sha256:8d9f72b733567900eee1c296d5d15facaf131cae4e538e439c574c15d6feccdf
- src/util/librarian_response.rs sha256:2d19d8f5b8c494ea2f21d3d462d07f43a40ab7b4568b36cbe92067cdde6bc20f
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-26 accepted confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: migrated from docs/boxes/knowledge/adr/2026-11-23-a-write-response-names-the-path-it-wrote.md on 2026-11-23
status_since: 2026-12-20
---

**Decision:** A write response names the path it wrote: `annotate_write_path` in `call_content` adds `abs_path` (an absolute path) or `rel_path` (otherwise) to the answer of every non-exempt write, promoting a bare `"ok"` to `{"status":"ok", …}`; this is a bounded widening of the no-echo convention, not its repeal, and the written content is never echoed.

**Scope:** The answers of the MCP write tools that take their target from `input["path"]`, the `doc` writes that name their target by id (`append_entry`, `link`; `doc` is now door-only via `codescout call doc`, `83e5e114a`, and `doc(augment)` is refused, `e66780f37`), and `doc(move)`, which answers `old_abs_path`/`new_abs_path` of its own. `annotate_write_path` also returns at once on answers that already carry `project_root`, `abs_path`, or `rel_path`. Not covered: `doc(update)`, which `name_the_target` does not name (`update` names `abs_path` itself, with `requested_id`, only when a worktree write lands on a shadow row: `src/librarian/tools/update.rs:1034-1040`); any second widening of no-echo by analogy; the content of a write.

**Context:** Decided 2026-08-31. Write tools answer `json!("ok")` under the no-echo convention, whose purpose is that a write does not echo the content it wrote. Operator rule `OP-4` declares `**Serves:** edit_file(path~/.claude), create_file(path~/.claude)`, and its predicate `names_path_containing` scans the response. The only path-shaped field a write response carried was `wrote_to`, the project root, so [[operator-rules:OP-4]] could never fire (`docs/issues/archive/2026-08-28-op-4-path-predicate-can-never-fire.md`). The path is captured from `&input` before `self.call` consumes it, cloning one string; it is keyed by absoluteness because the matcher scans both keys and a relative path under `abs_path` would be a lie the matcher does not notice; it is gated on `is_write` and the annotation exemption list, not on whether the call was pinned; it never overwrites a path the tool set itself.

**Alternatives considered:**
- Match the predicate against the call input instead of the response, leaving no-echo intact. Lost on blast radius, measured: it widens `route()` → `Shape::matches` → the predicate, a signature that the guide section-grain feature also depends on, while this decision touches `call_content` only and broke 0 of 44 `json!("ok")` assertions. Measured, "bend a signature" was the larger change, not the contained one.

**Consequences:** Now easier: a path predicate of an operator rule or a guide section can match a write; the caller sees where a write landed. Now harder: in a single-checkout repository this is a change of the response shape (a string becomes an object), not one more field, which is the baseline for sizing any future widening. In a compact JSON answer the path costs `14 + len(path)` bytes on an object and `25 + len(path)` bytes on a promoted `"ok"`.

**Change scenarios absorbed:** A new write tool that takes `path` is named with no code of its own. A new path-predicate rule over writes needs no change of the router.

**Revisit-when:** A write tool needs to answer with a path it did not take from `input["path"]` (it happened once, for `doc`; see the 2026-10-17 amendment). `names_path_containing` scans more keys than `abs_path`, `rel_path`, `old_abs_path`/`new_abs_path`, `items[]` and `violations[].path`: then re-check the absoluteness keying. No-echo is revisited as a whole.

**Evidence:** As of 2026-11-23:
- `src/tools/core/types.rs:675-691` (`annotate_write_path`): promotes a string, keys by `Path::is_absolute`, `entry(key).or_insert_with`; called from `call_content` at `:2045-2047`.
- `src/tools/core/types.rs:631-634` (`annotate_write_root`): returns at once when `list_git_worktrees(root)` is empty, so `wrote_to` exists only where linked worktrees exist.
- `src/librarian/tools/artifact.rs:204-221` (`write_target_id`): `append_entry`, `update_entry`, `augment` by `id`; `link` by `dst_id` when its `rel` is superseding (`link_text::is_superseding`) and by `src_id` otherwise; no other action.
- `src/librarian/tools/artifact.rs:238-270` (`name_the_target`): resolves the id through `peek_write_target`, names the landed row's `abs_path` unless the result names a path, adds `requested_id` when the landed id differs.
- `src/util/librarian_response.rs:35-57` (`names_path_containing`): scans `abs_path`, `rel_path`, `old_abs_path`, `new_abs_path`; a result that carries a `collection` string (a box entry) matches no path.
- `src/librarian/tools/link.rs:169,181-182`: `resolve_write_target` for the source and, for `supersedes`, for the destination.

**Confidence basis:** High on the mechanism, asserted end to end: `op_4_routes_on_a_write_response_the_pipeline_produced` feeds `route()` a response that came out of `call_content`, with a negative control for a path outside `~/.claude` (`src/tools/core/tests.rs:3204`).

## Amendments

**2026-10-16: `wrote_to` was never universal.** The 2026-08-31 text said `annotate_write_root` promotes `"ok"` for every unpinned write, and called the path "already half-present as `wrote_to`". Both overstated it: `annotate_write_root` returns at once in a repository with no linked worktrees, a gate older than this decision. In a repository with linked worktrees the account stands; in a single checkout `annotate_write_path` is the first change of the write response shape (`"ok"` to `{"status":"ok","rel_path":…}`) for every non-exempt write, pinned or not. The decision is unchanged.

**2026-10-17: the `doc` tool names the row it wrote, taking the path from the catalog.** `doc` names its target by `id`, so four `doc` writes answered with no file and the guide router, which reads the result, could not pick the section written for a tracker write (`docs/boxes/quality/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md`). A second mechanism, `name_the_target` in the `doc` dispatcher, resolves the id in the catalog and puts `abs_path` on the result, promoting a bare `"ok"` the same way. What holds: the path named is the row the write landed on (in a worktree session, the overlay shadow, computed by `peek_write_target` without forking); the scope is `append_entry`, `update_entry`, `augment`, `link` and `move`, and not `update`, because naming a status change delayed the librarian's anti-wipe sections (measured), so any further action needs the same measurement; input-threading stays rejected; the row is looked up after the write, under a second catalog lock, so a concurrent `merge_worktree` can make the advisory name the main row or none, which is cosmetic. A `link` names the row whose file it wrote: the source for a plain edge, the destination for `supersedes`.

**2026-10-24: a `supersedes` destination goes through the overlay, and is named through it.** `link::call` now resolves a `supersedes` destination with `resolve_write_target` before it writes, as it does the source, so from a worktree session `status: superseded` goes to the destination's shadow and the main checkout's file is untouched until `merge_worktree`; the result names the shadow path. The link edge, the `superseded_by` event and `superseded.id` still carry the `dst_id` the caller passed. This corrects item 5 of the 2026-10-17 amendment, which named the destination as passed.

**2026-11-26: every derived `doc` write names itself.** The `doc` dispatcher's second mechanism (`name_the_target` with `write_target_id`) is gone. `append_entry`, `augment` and `link` run on the checkout's derived index and answer with the `key` and `rel_path` of the document whose file they wrote, built where the write is made: `write_target::name_answer` (`augment`, `link`, which promotes a bare `"ok"` to `{"status":"ok", …}`) and `append_entry_derived::name_ledger` (`append_entry`); `update_entry` always refuses. The answer carries the 16-hex `id` only where the key cannot address the file, and no `abs_path` or `requested_id` *(superseded by K3: `name_answer` and `name_ledger` never add a 16-hex `id` or `artifact_id`; see `Reaffirmed 2026-12-20`).* The decision is unchanged: the guide router still reads a path from the result, now `rel_path`. The 2026-10-17 and 2026-10-24 amendments describe the retired mechanism and the old arm's overlay behaviour.

**2026-11-28: a held write names no path.** `annotate_write_path` returns at once on a response that carries `pending_ack` (`is_held_write`, `src/tools/core/types.rs`; commit `4cf8b9827`, 2026-11-26). A write held for acknowledgement has written nothing, and an `abs_path` or `rel_path` on it would read like a landing that did not happen: a held `edit_file` carried both while the file was unchanged. So "every non-exempt write" in the Decision means every write that landed. The mechanism, the keying by absoluteness and the exemption list are unchanged. A check on 2026-11-28 found the other anchored code unchanged in meaning: `names_path_containing` scans the same shapes, and `doc(move)` still answers `old_abs_path` and `new_abs_path` (`src/librarian/tools/mv.rs:582-583`).

## Reaffirmed

2026-11-27: 2026-11-28: checked annotate_write_path, names_path_containing and the move answer at the bytes. The decision holds. One exception was missing and is now an amendment: a held write (pending_ack) gets no path (4cf8b9827). The change of librarian_response.rs in eb1fde7d1 touched only a test input.

2026-12-20: Checked `annotate_write_path`, `name_answer` and `name_ledger` at the bytes. The decision holds. Three details of the text above are older than the code. (1) `annotate_write_path` also returns at once on an answer that carries `project_root`, `abs_path` or `rel_path`: an activation names its own directory, and a path the tool set is kept. (2) `name_answer` and `name_ledger` add `key` and `rel_path` and never a 16-hex `id` or `artifact_id` (K3); the 2026-11-26 amendment says the id is added where the key cannot address the file, which no longer happens. (3) `doc(augment)` is refused (e66780f37), so `name_answer` serves `link` only, and `doc` is reached through the door (`codescout call doc`), not as an MCP tool (83e5e114a).
