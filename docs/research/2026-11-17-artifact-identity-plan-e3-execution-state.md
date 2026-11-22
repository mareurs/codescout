---
id: '770f15e408d7c647'
kind: research
status: active
title: Plan E3 — execution state
tags:
- artifact-identity
- plan-e
- key-addressing
topic: artifact-identity
---

# Plan E3 — execution state (built and gated on `feat/e3-key-addressing-20261117`, not yet on `experiments`)

**The heading above is stale: E3 LANDED on `experiments` as `63ec66c60` (see "What landed on the branch").** Written 2026-11-17, updated at the landing. Plan `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e3-key-addressing.md` (`4977b4449ac88981`), scout `02d716631c64e393` (§ E3, Q4, Q7), E2 state `82be9a55b2fe0746`, session log `abff63149e3c24e8` F-34 and F-35.

## What landed on the branch

Worktree `.worktrees/e3-key-addressing-20261117`, branch `feat/e3-key-addressing-20261117`, base `a9faf6c91`, tip `28503a5a5`.

**LANDED 2026-11-17 on `experiments` as `63ec66c60`** (fast-forward of the branch after two merges of `experiments` into it: `f4ff6d7c0`, then `63ec66c60` when the cutover-fields branch moved `experiments` to `c5e8734f4`). Gate green on that exact commit: FMT/CLIPPY/LEAN/DEFAULT=0, 11118 lean and 11216 default tests, Python light lane. The first gate on `f4ff6d7c0` had one red default-lane test, `tools::provenance_fence_context::tests::native_formatter_sanitizes_the_actual_shell_environment`; it passed alone 3 of 3 and on a full rerun (bug `6c1347bf8669bc68`, cause not established). The six peer-staged files stayed untouched. Worktree and branch are removed. The SDD ledger is kept in the main checkout's `.superpowers/sdd/2026-11-17-artifact-identity-plan-e3-key-addressing/` (git-ignored). Session-bridge notice 8 told the peers. Nothing is pushed. Smoke test done after a release build and `/mcp`: `doc(get, id="[[observer-blindness-long-form]]")` resolved to `docs/conventions/observer-blindness-long-form.md`; `doc(get, id="conventions")` is refused as an unknown key (correct: `conventions` is a memory topic, and `docs/conventions/` has no catalogued README).

- `5dfa17899`, `48a1cb5cf` (Task 1): `document_id_of(conn, main_root, worktree_root: Option<&Path>, &Reference)` in `src/librarian/catalog/cite_text.rs`, the inverse of `grammar_form_of`. `population_of` now delegates to `rows_under`. In a worktree session the population is the main checkout's rows overlaid by the worktree's rows, keyed by repo-relative path (F-35).
- `de26904df` (Task 2): `src/librarian/tools/doc_ref.rs` (`resolve_doc_refs`, `resolve_one`, `key_fields`), called at the top of `Artifact::call`, before the audit stamp, `write_target_id` and the flatteners. Two existing test fixtures moved from a lowercase non-hex id to a 16-hex fixture id (ruling R5).
- `851270603` (Task 3): the `id`, `src_id`, `dst_id` descriptions name the key forms; `TOOL_SURFACE_CHAR_BUDGET` 57_664 to 57_574 (the tip measured 57_578, so 86 bytes were free headroom); one row and three clause cuts in `src/prompts/guides/librarian.md` to stay under the emission-byte ceiling.
- `d3a59e895`, `62a04b9bb` (final-review fix wave): keys resolve only in the fields the action reads (`key_fields`); correct refusal texts for bracketed or uppercase hex, repo-qualified entries and shared keys; a vacuous dispatcher test made real again; `scripts/file-provenance.py` attributes a `doc` write made by key when the key names one catalogued document.
- `28503a5a5`: the plan names `key_fields`.

Gate on `28503a5a5`: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` green (FMT 0, CLIPPY 0, LEAN 0, DEFAULT 0; nextest 11095 lean and 11193 default; Python 1842 passed, 7 skipped). Not covered by the gate: the three heavy Python suites, the server-stack feature, the local ONNX path.

Q4 check: the branch changes nothing under `src/librarian/derived/` or `src/cli/` and not `tests/inline_gates.rs`; `derived_catalog_in` and `DERIVED_CATALOG_REL` appear only in `src/cli/cutover.rs` and `src/librarian/derived/schema.rs`.

## Rulings (full text in the ledger `.superpowers/sdd/2026-11-17-artifact-identity-plan-e3-key-addressing/progress.md`, git-ignored, in the worktree)

- R1 the guide row may grow within the section cap. R2 Task 4 is controller work. R3 `with-slot.sh` and Opus reviewers.
- R4 refusals reach the `doc` caller without the "cite refused:" prefix. R5 two fixtures edited in the commit that falsifies them.
- R6 a document the worktree deleted while main still has it: the key gives the main id and a write is refused recoverably. Accepted until E7.
- R7 one Opus fix wave. R8 four Minor findings parked at the cap (below). R9 the plan names `key_fields`.

## Known limits and parked findings

- `scripts/file-provenance.py` `key_index` raises `TypeError` on a non-text `abs_path` row, and nothing in `scan_provenance` catches it. The key is resolved at scan time against today's catalog, so a narrow race can credit a call to a different file. The docstring says the catalog is never cached across scans, but `_LIVE` and `_CATALOG` are process-global.
- The Python `_KEY_FIELDS_BY_ACTION` is a hand copy of the Rust `key_fields`; no test ties them. No gate ties `key_fields` to the verbs' `Args`.
- Unfixed Minor findings from the task reviews: hex-passthrough test does not prove the lock is never taken; plain-spelling tie-break untested; `root.display()` where `root_text` is meant; uppercase stem and nested worktree untested; unscoped "Input also takes a key" in `librarian.md`; no surface says what a key is.
- The live MCP adapter was exercised once by hand after a release build and `/mcp` (see "What landed on the branch"); no automated test drives a key through `LibrarianAdapter::call`.
- Bug `75cf05ec401150d3`: a key in `event.also_mutates` or a `superseded_by` `target_artifact_id` fails as a non-recoverable foreign-key error (older behaviour, now more reachable).

## Duties for E4 and E7

- E4 needs a second resolver: `derived.db` has a `document` table with `rel_path` and `key` and no id column, so key to `rel_path` to `artifact_id_from_abs(root/rel)`. E4 calls `resolve_doc_refs` from `src/cli/doc.rs` (nothing there calls it now), rewords the refusal that names `librarian(action="reindex")`, edits the three tests that assert "reindex", and shows keys in `doc` output so an agent can learn one.
- E7 deletes the overlay: the rule lives in `document_id_of`'s worktree merge and in `resolve_one`'s `main_root` branch; five tests encode it and will flip.
- Peer branch `feat/key-uniqueness-race-20261117` touches only `src/librarian/tools/create_lifecycle.rs` and tests; no overlap with this branch.

## How E3 ran

Subagent-driven: Sonnet implementers, Opus task reviewers, a Sonnet scoped re-review (Task 1), one Opus whole-branch review, one Opus fix wave, one Opus scoped re-review, then the gate in the background. Task 1 needed one fix round (spec miss and an untested case), Task 2 one `NEEDS_CONTEXT` stop (two existing tests went red on lowercase non-hex fixtures), Tasks 2 and 3 passed their reviews first time. The whole-branch review found two problems no task review could see: provenance blind to keys, and a test made vacuous. Targeted cargo runs need `TMPDIR` on `/dev/shm` (`with-slot.sh` ignores `CODESCOUT_GATE_TMPFS_BASE`); under the on-disk temp base 23 unrelated librarian tests are red (bug `3c5fa35d9d2754a7`).
