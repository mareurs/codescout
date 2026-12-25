---
kind: entry
status: open
title: 'Albert''s feedback: state'
created: 2026-12-13
entry_kind: stream
log:
- '2026-12-13 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the memory topic `albert-feedback-state` on 2026-12-14.** Its heading was: Albert's feedback: state (written 2026-11-18, checked 2026-11-27).

RESUME HERE. Ledger: `docs/boxes/quality/albert-feedback/` (key `albert-feedback`; each entry carries its fix provenance). The batches as received: `docs/trackers/albert-feedback/batch-2026-11-part1/` and `batch-2026-11-part2/` (sha256 of part 2: `cd6b908a…e593a`). Every fix below is on `experiments`. `origin/experiments-albert`, the public branch for Albert's testing, was deleted on 2026-12-25 on the operator's word; its commits are on `origin/experiments-micurs`. `origin/experiments` is not pushed.

## Done and verified live (details: the ledger entries and `git log`)
- Index, tree, rename, CRLF, `create_file` and activate fixes (A-004 to A-009, A-013, A-015, A-101, A-102): code `7eab3a15d`, `c97d074f9`.
- `search_by_description` (then named semantic_search): `limit=0` refused, `limit>100` lowered with `limit_note`, `score_note` when the score does not measure relevance, `offset` read (a window above 500 refused), `detail_level` refused by name and gone from the schema (`src/tools/semantic/detail_level.rs`).
- `references`: `offset` pages the result, a capped result says `showing N of T — offset O; pass offset=N`, a cut group reads `(7 of 49)` (`src/tools/file_page.rs`, `src/tools/symbol/references_page.rs`). `grep` group labels read `(4 of 12)` when the collection finished (`stamp_file_totals`); after an early stop the count is only a floor and the label stays the shown count.
- A-011: `config.project.languages` is detected from the files when the config has no `languages` key (`src/config/detected_languages.rs`).
- A-017 items: `memory(recall)` snippet and RFC 3339 `created_at` (`src/tools/memory/recall_view.rs`); an entry create returns `collection`; `memory(read)` of a missing topic gives up to five `did_you_mean` names and `available_count`.
- Schema scan `every_schema_property_of_every_tool_is_read_by_its_call` (`src/server/schema_reads_tests.rs`) checks that each `input_schema` property name appears in the source that serves its tool. It checks that a name appears, not that the read honours the value; `doc` and `librarian` share one directory, so their check is weak (`param_probe.rs` covers them). `call_graph` `detail_level`: any value but `exploring` and `full` is refused by name.
- A-012 closed `wontfix` (the canonicalized system temp dir is an allowed root, `classify_write_path_in`). A-103 and A-104 fixed in `75b387676` (refresh prompt in `src/prompts/refresh_reads.rs`; the `pending_ack` wording says "until this project is next activated").
- A rename on a loading language server: `explain_rename_refusal` (`src/lsp/client.rs`) says the server may still be loading. `call_graph` adds `completeness_warning` when a hop times out (`attach_analysis_failures`).

## Open
- `memory(recall)` has no relevance floor, on purpose. Measured 2026-11-19 (24 queries, one store): relevant hits score 0.31-0.53 and unrelated 0.24-0.43, so no fixed floor is defensible. A gap of 0.05 or more between rank 1 and rank 2 separated 7 of 8 on-topic queries from all off-topic ones. The data supports a caller-set `min_score` (default off) or a "no confident match" note. The live backend (sqlite-vec scores are `1/(1+dist)`, not cosine) was not confirmed. No decision.
- A-010 (needs a run that may activate a fixture) and A-016 (cold LSP). Not done: a per-language readiness field in `workspace(status)` (needs an `LspManager` readiness API and a design choice).
- A collection-mode readme create still lacks `collection` (residual [[2026-11-18-a-collection-mode-create-of-a-readme-carries-no-collection]]).
- A `grep` floor label could say `(2 of 13+)`.
- Bug of 2026-11-19, `docs/issues/2026-11-19-targeted-cargo-test-fails-under-the-ambient-tmpdir-that-the-gate-avoids.md`: targeted `cargo test` fails under the ambient `TMPDIR`; the gate sets its own. `/home/marius/.cache/cc-tmp/.git` exists on 2026-11-27. Root cause not established.
- Flaky under full-suite load, not filed: `server::guide_hint_tests::the_first_destructive_call_is_held_and_serves_its_guide_before_the_side_effect` failed once with "destination 'docs/specs/gate-fixture-moved.md' already exists" on the re-issued `doc move`; it passed 5 of 5 alone and in the next two full gates.
- Left on purpose: `read_file` with a negative `start_line` reads it as absent (a test pins it). A-007 post-edit parse guard for rename.

## How to continue
1. Work in a worktree off local `experiments` (`git worktree add .worktrees/<name> -b fix/<name> experiments`), not `origin`. Pin calls with `workspace=<abs path>`. New functions go in a NEW file: `edit_file` refuses text with a `fn` definition; `create_file` with `overwrite: true` or `ack` replaces a stub; `edit_code` (`action=remove`, `symbol=`) deletes a function.
2. TDD: write the tests with a no-op stub, watch them fail for the right reason, then implement. A stub that makes some tests pass is fine; name them as boundary tests. `cargo test` takes one `TESTNAME` before `--`; give several filters after `--`.
3. Before a gate, run `free -m` and read `available`. `earlyoom` (`--prefer rustc|cargo|clippy-driver|rust-analyzer`) kills `rustc` and `clippy-driver` of every session under memory pressure. A gate that ends with `could not compile` and `signal 15` is a kill, not a code error: confirm in `journalctl -g earlyoom`, wait for free memory, and run the whole gate again. A lane that did not finish is not green.
4. `./scripts/gate.sh` in the worktree (about 9 minutes). Format your own files first. `./bundled/fmt-mine.sh` refuses paths whose writer the recorder cannot attribute, even in your own worktree; after checking ownership from your own history, run `rustfmt --edition 2021 <those paths>`. Removing a test can leave a double blank line.
5. A targeted `cargo test` run uses the ambient `TMPDIR`. `/home/marius/.cache/cc-tmp/.git` exists (a peer made it), so three `tools::grep` "outside a git repo" tests panic on their precondition there. The gate has its own `TMPDIR` and runs them.
6. Removing or renaming a tool parameter breaks the docs: `tests/doc_tool_refs.rs` scans the manual's JSON payloads for parameters the tool no longer declares. Grep `docs/manual` for the parameter before the gate.
7. `git rebase experiments`, check `git diff --stat <old-base> experiments -- src tests Cargo.toml Cargo.lock scripts docs/manual` for code that landed. Compare `git show <sha> | git patch-id --stable` before and after the rebase. Then `git merge --ff-only` in the main checkout.
8. `./scripts/rb.sh`, the operator types `/mcp`, then verify live (`workspace(status)` shows `git_sha`; `git merge-base --is-ancestor <sha> <git_sha>`) and only then archive the bug: `doc update` with Fix provenance (`closed` goes in `extra`; a settled `unverified` becomes `CLEARED <date>. Was: …`, never a deleted field), `doc move`, re-point the citations, `git add` both halves, commit by pathspec. A first `doc move` returns the guide and does not run; send it again.
9. `scripts/worktree-remove.sh [--stop] <abs path>` refuses while a rust-analyzer mux started by your own activation holds the worktree. Check with `ss -xp` that the only client is your own session, then `--stop`.
10. A longer schema description can break `server::tests::tool_surface_under_budget` (57574 chars). Shorten it before raising the budget.

## Code it rests on
The topic anchored these files; the entry cannot, so check them by hand when you resume:
- `src/config/detected_languages.rs`
- `src/tools/semantic/detail_level.rs`
- `src/tools/file_page.rs`
- `src/tools/symbol/references_page.rs`
- `src/tools/memory/recall_view.rs`
- `src/server/schema_reads_tests.rs`
