---
id: f13f92d6ec714e8b
kind: bug
status: fixed
title: 'The `memory` tool cannot append to or edit a topic: every change resends the whole file, and the cheaper route is shown only in a refusal'
owners:
- marius
tags:
- cluster/unclassified
closed: 2026-11-19
opened: 2026-11-19
severity: high
unverified: 'Not established: whether the section actions behave the same on the private store and on every nested topic layout (the tests cover the private store and a workspace member, not a deep nesting); how many tokens one rewrite costs (only bytes and changed lines were measured); the fix is not integrated, so the SHAs in `## Fix provenance` are the branch''s and may change on integration (the patch-ids stay); no live run on a rebuilt binary after `/mcp`, the tests drive `Memory.call`. CLEARED 2026-11-19: the full gate (`./scripts/gate.sh`) ran green on an integration of the branch @ 502a45131 with `experiments` @ 0aaea880e (exits FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0; Python light 1976 passed). The gate does not cover the heavy Python suites, server-stack and the local ONNX path (CI jobs python-heavy, test-server-stack, local-embed).'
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

Answered 2026-11-19 by the probe in `docs/superpowers/specs/2026-11-19-memory-intent-core-design.md` (§ Other facts): `memory(write)` of a scratch topic citing `src/lib.rs` gave an anchor for `src/lib.rs`; an `edit_file` `insert_after` that cited `src/main.rs` left the sidecar unchanged. So an edit through `edit_file` leaves a new path reference untracked, and the section actions of the fix re-anchor the section they change.

## Hypotheses tried

1. The shrink guard is the fix for this. Rejected: it removes the silent data loss and leaves the surface as it was. Its refusal text still tells the caller to "read the topic first and write the whole document back with your edit folded in".
2. `edit_file` is blocked on memory files. Rejected by the probe: it works.

## Fix

Fixed on the branch `feat/memory-intent-core-20261119` as step 1 of `CAP-14` (spec `docs/superpowers/specs/2026-11-19-memory-intent-core-design.md`, plan `docs/superpowers/plans/2026-11-19-memory-intent-core-step-1.md`). The SHAs below are the branch's and may change on integration; the patch-ids in `## Fix provenance` stay.

- **Pure section functions** (`src/memory/intent/text.rs`): append to a section, replace one, edit one occurrence inside one, drop one with its subsections. A subject matches by normalised equality, never by prefix; the match is level-aware; the document title is never a section; CRLF documents stay CRLF; every input mistake is a `RecoverableError` with a hint and the nearest names.
- **Section-scoped anchors** (`src/memory/anchors.rs`): a section write re-hashes only the paths its section cites, keeps the hash of a path another section still cites, and a drop prunes an anchor whose last citation left.
- **Guarded section write** (`src/memory/guarded.rs`): read, change and write under one lease. A section write has no shrink check; the whole-topic `write` keeps it. One function serves both modes, so no caller can get the write without the anchor step.
- **Box route** (`src/memory/intent/boxes.rs`): `add`, `edit`, `now`, `close`, `read` with a query and `list` on a box go through the registered `doc` tool, so the box's own checks apply. An entry made this way is not committed; the answer says so, names the entry file and says it is committed with git (the box's own `add` verb files a new entry and cannot commit it). In a linked git worktree the box write verbs are refused and name the main checkout, because `doc` would read the main checkout's entry and write a fork of it in the worktree; box reads work there. `project_id`, `private` and `include_private` are refused by name on a box action.
- **The `memory` tool** (`src/tools/memory/mod.rs`, `src/tools/memory/intent.rs`): the advertised actions are `read`, `list`, `add`, `edit`, `now`, `close`, `drop`, `write`, `delete`, `reviewed`. `read` with a `query` is the semantic search `recall` was, and a zero-hit answer names the store it searched. `remember`, `recall`, `forget` and `refresh_anchors` still dispatch and are not advertised. A topic held only by the main checkout, or only by a workspace member's own layout, is refused for a section action without a write hint. The `memory` row of the tool surface went from 2206 to 2185 characters.
- **Prompt surfaces and docs** (`src/prompts/builders.rs`, `src/prompts/source.md`, `src/tools/onboarding.rs`, `src/tools/semantic/semantic_search.rs`, two fixtures, `docs/manual/src/tools/memory.md` and nine other manual pages (`architecture`, `introduction`, `tools/workflow-and-config`, and the concept pages `memory`, `cross-process-write-serialization`, `local-embedding-offline`, `memory-sections-filter`, `output-modes`, `retrieval-stack`)): they teach `read` with `query`, `add` and `reviewed`. The refusal of the shrink guard names `add`, `edit` and `drop` for a one-section change instead of `edit_file`. `ONBOARDING_VERSION` went from 34 to 35 because the stored system prompt and the onboarding slice changed.

Two defects found on the way are filed as their own bugs: `memory(delete)` on a topic held only by the secondary layout, and empty `.git` directories under the default `TMPDIR`.

## Tests added

75 tests added or changed across these files (each name is a test function):

- `src/memory/intent/text.rs`: the pure section functions. The red test the bug asked for is `append_to_one_of_ten_sections_leaves_the_other_nine_byte_identical`. Others: `append_to_a_missing_section_adds_it_at_the_end`, `replace_section_refuses_a_body_that_would_swallow_the_heading`, `edit_in_section_refuses_an_old_string_that_occurs_twice`, `crlf_documents_stay_crlf_for_append_replace_drop_and_create`, `a_bare_subject_at_two_levels_is_refused_naming_every_line_and_a_spelled_one_resolves`, `a_bare_subject_never_binds_the_document_title`, `append_creates_s1_when_only_s10_exists_and_leaves_s10_untouched`, `drop_of_s1_with_only_s10_refuses_naming_s10_and_removes_nothing`, `input_mistakes_are_recoverable_errors_that_carry_a_hint`.
- `src/memory/intent/topic.rs`: `topic_apply_maps_each_verb_to_its_section_function`, `topic_apply_adds_the_topic_name_to_a_not_found_error_and_keeps_the_hint`.
- `src/memory/anchors.rs`: `a_section_write_keeps_the_hash_of_an_anchor_cited_only_by_another_section`, `a_section_write_rehashes_an_anchor_its_new_section_cites`, `a_section_write_adds_a_new_path_cited_by_its_new_section`, `a_drop_prunes_an_anchor_whose_only_citation_left`, `a_drop_keeps_an_anchor_another_section_still_cites`, `a_write_that_leaves_no_anchor_removes_the_sidecar`.
- `src/memory/guarded.rs`: `section_write_reads_and_writes_under_one_lease`, `section_write_skips_the_shrink_guard_for_a_large_drop`, `section_write_on_a_missing_topic_names_write`, `section_write_in_the_private_store_writes_no_sidecar`, `whole_topic_write_still_refuses_a_shrink_over_half`.
- `src/memory/intent/boxes.rs`: `box_add_creates_an_entry_and_says_it_is_not_committed`, `box_add_refuses_a_live_entry_with_the_same_normalised_title`, `box_add_with_an_undeclared_kind_lists_the_allowed_kinds`, `box_now_replaces_only_the_now_section`, `box_close_writes_the_closed_section_and_the_status`, `box_query_returns_entries_of_that_box_only`, and six more on `now`, `close`, `edit`, `list` and a query with no hit.
- `src/tools/memory/tests/intent.rs`: `the_schema_advertises_the_ten_intent_actions_in_order`, `every_advertised_mutating_action_is_a_write_and_reads_are_not`, `the_unadvertised_actions_stay_writes_and_stay_dispatched`, `reviewed_clears_staleness_as_refresh_anchors_does`, `read_with_query_returns_what_recall_returns`, `a_zero_hit_read_with_a_query_names_the_store_it_searched`, `a_section_verb_on_a_topic_only_the_other_layout_holds_is_refused_without_a_write_hint`, `add_to_a_topic_held_only_by_main_refuses_and_names_main`, `box_actions_without_a_doc_tool_say_the_librarian_runtime_is_absent`, `topic_actions_work_without_a_doc_tool`, `box_actions_reach_the_registered_doc_tool`, and five more on routing and re-embedding.
- `src/server.rs`: `the_server_hands_the_registered_doc_tool_to_the_memory_box_route`.
- Changed because the schema or the text changed: `tests/doc_tool_refs.rs`, `src/tools/run_command/tests.rs` (the `ONBOARDING_VERSION` pin), the two prompt-surface fixtures.

The red run for the tool step (`scripts/with-slot.sh cargo nextest run --workspace --no-default-features --lib -E 'test(/tools::memory::tests::intent::/) | test(the_server_hands_the_registered_doc_tool_to_the_memory_box_route)'`): 16 run, 2 passed, 14 failed with `unknown action 'add'` and its kin. Green on the branch: the full lean suite after the tool step (`42e7713a8`), 11816 run and 11816 passed (`TMPDIR=/var/tmp/<clean dir>`); the memory, budget and `doc_tool_refs` tests after the fix of `9669e7080`, 181 run and 181 passed; the prompt-surface, memory, onboarding, `doc_tool_refs` and budget tests after the prompt-surface commit `afcb4099f`, 675 and 33 run, all passed. The full gate ran green on 2026-11-19 on an integration of the branch @ 502a45131 with `experiments` @ 0aaea880e (FMT, both clippy lanes, lean and default nextest all exit 0; Python light 1976 passed, 7 skipped). It does not cover the heavy Python suites, server-stack and the local ONNX path (CI).

## Fix provenance

Branch `feat/memory-intent-core-20261119`, in commit order. SHAs are the branch's and may change on integration; the patch-id is the stable pointer.

- **SHA:** `f974fe939` (`feat/memory-intent-core-20261119`)
- **patch-id:** `1103d48cb9587641d43525df77a2f9d3a6b36029`
- **SHA:** `333125969` (`feat/memory-intent-core-20261119`)
- **patch-id:** `c86bd9fec780860fd8240949a37b06fb9d0eb49b`
- **SHA:** `3e5b47fcb` (`feat/memory-intent-core-20261119`)
- **patch-id:** `2d6b141012be314460a79c94fc0ce58c9dff1b31`
- **SHA:** `939a7aa24` (`feat/memory-intent-core-20261119`)
- **patch-id:** `1180f4daa6edfd230f37be75000ee488d88aa3c8`
- **SHA:** `fd050dcea` (`feat/memory-intent-core-20261119`)
- **patch-id:** `f2b7fb4656ebcabef000f80b6d4a539434075a48`
- **SHA:** `b0cdfe3c2` (`feat/memory-intent-core-20261119`)
- **patch-id:** `13571a1a5aac0320c5959d683f2bc2028c9090ec`
- **SHA:** `4ec552325` (`feat/memory-intent-core-20261119`)
- **patch-id:** `13386917f26a63551ba0864a8a3f3b973227d01a`
- **SHA:** `42e7713a8` (`feat/memory-intent-core-20261119`)
- **patch-id:** `efc44776c17e27291816f138e599963570ea34d0`
- **SHA:** `9669e7080` (`feat/memory-intent-core-20261119`)
- **patch-id:** `91099d9161f89b62fca58d1822293456f47dfc91`
- **SHA:** `afcb4099f` (`feat/memory-intent-core-20261119`)
- **patch-id:** `9189a8ac4da0cec81fe9a7be8f48dc721f212205`
- **SHA:** `4a068d017` (`feat/memory-intent-core-20261119`)
- **patch-id:** `b72f9eb273f0e825d8242467a349e894dfcb85bf`
- **SHA:** `0cb294d7a` (`feat/memory-intent-core-20261119`)
- **patch-id:** `0ed709dc0319c6f09d953b6b71925d782f4e0fd4`
- **SHA:** `e69f6a6cf` (`feat/memory-intent-core-20261119`)
- **patch-id:** `84c9ca325ea7eee2db9b6635178ca976b49c7cd0`
- **SHA:** `724226548` (`feat/memory-intent-core-20261119`)
- **patch-id:** `4d7ba4984e33d8431f6eed1fffe899850828e6a4`
- **SHA:** `9fbe2c632` (`feat/memory-intent-core-20261119`)
- **patch-id:** `7a56eccd7bdd67870f432d98296e4137ac8b4a56`

## Workarounds

None needed after the fix: `memory(action="add" | "edit" | "drop", topic=..., subject=...)` changes one section. Before it, the route was `edit_file` addressed by heading on `.codescout/memories/<topic>.md`, which leaves a new path reference without an anchor.

## Resume

> **CLOSED 2026-11-19 on the branch `feat/memory-intent-core-20261119`; not integrated yet.** Step 1 of `CAP-14` is done. Read `docs/trackers/capability-proposals.md` `CAP-14` and the spec for what follows: step 2 adds the CLI verbs (and the box commit) once the door records usage, and the eight live `-state` topics move to a stream box at migration.

Open on this bug: the integration (the full gate already ran green on an integration, 2026-11-19), after which the SHAs here need no change if the patch-ids are used. Nothing else is owed.

## References

- `docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md`
- `docs/trackers/capability-proposals.md` `CAP-11` (a doctor check that reconciles memory files with memory points) and `CAP-14`.
