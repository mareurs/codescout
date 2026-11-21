---
id: '93de593ce2a410de'
kind: research
status: draft
title: Plan E4c-1 — execution state
owners:
- marius
---

# Plan E4c-1 — execution state (2026-11-20)

**LANDED 2026-11-20 at the operator's word ("land it"):** `integration/identity-e4-e8-20261117` fast-forwarded `c93e1abf9` to `160f2fddb` (fetch from the main checkout; ancestry checked first). Worktree removed (a kotlin-lsp mux that held it was stopped), branch `feat/e4c-consumers-20261119` deleted after `merge-base --is-ancestor`; the SDD workspace went with the worktree. Not pushed, not on `experiments`. The text below was written before the landing. Branch `feat/e4c-consumers-20261119`, head `160f2fddb59008cb9cca785b802a0e2f1d67990f`, base `c93e1abf9` on `integration/identity-e4-e8-20261117`. The gate is green on exactly `160f2fddb` (FMT, CLIPPY, LEAN, DEFAULT, Python all exit 0; 537 s). Nothing is pushed and `experiments` does not carry E4c-1.

Plan: `docs/superpowers/plans/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli.md` (doc id `6e5b5c8ee5e08d48`). Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`.

## Commit chain (base `c93e1abf9`)

| Step | Head | Subject |
|---|---|---|
| Task 1 | `feec65f0c` | derived get, find and workspace_state_at show key and rel_path |
| Task 2 | `5d88500b9`, `6a3c68c60` | create results and routed writes carry rel_path; key is null when the name gives none |
| Task 3 | `f52189046` | codescout doc runs through the dispatcher, so keys work on every verb |
| Task 4 | `52fa68b35`, `208c90850`, `336b2519c`, `5e908d213` | the CLI reads the derived index; probe row; umbrella pin; concurrent cold read bug and probe rows |
| Task 5 | `52c9b0e63` | box verbs and the human CLI output use rel_path and key |
| Task 6 | `0c045b194`, `7f682eb63` | guide, manual, probes; link answer wording |
| Final fix wave | `172c6251e`, `0a7f50402`, `3e8546961` | manual truthfulness, probe cleanup, CLI key tests, drop the unreachable write_ack key branch |
| Merge | `509966b8f` | `experiments` at `8c7614f3f` merged (conflicts: doc.rs, tools/mod.rs, scripting.md cut to 1,996 B) |
| Residual | `160f2fddb` | residual wording after the final review |

Reviews: every task and fix round reviewed by Opus; whole-branch Opus review "ready to merge with fixes", one fix wave, one scoped re-review (all addressed).

## Rulings made by the controller (each with its cost if wrong)

1. Pre-flight scan clean apart from the `name_the_target` unknown for link/augment; carried as a verify-first instruction (verified in Task 2; costs a re-dispatch if wrong).
2. `create` results show `key: null` when the key space gives none (R5 text and R4 "key always present"). Cost: one line and three test expectations.
3. `link` with the twin skipped returns `{ok:true, text_twin, ..}` with no `status`; `write_ack` accepts both shapes.
4. Two existing CLI tests switched from `definitely-not-a-real-id` to a 16-hex id: that text is a valid key now (G6 consequence). Cost: a CLI user passing a non-hex id gets the key-resolver message.
5. Human `write_ack` prints `ok` plus `text twin: <reason>` for a skipped twin. Cost: delete a 3-line block.
6. Task 4 fix round: reproduce the lock failure and file a bug, no remedy in the plan (a remedy touches the derived index's lock design).
7. Task 6 step 2 (full gate) runs once on the exact merged commit, not inside the task. Cost: one extra gate run.
8. Task 6 fix round: do not raise the p50 CEILING; shorten guide bytes instead.
9. One final fix wave, then one scoped re-review, then the merge, then the gate.
10. Task 5's `key` branch of `write_ack` removed: unreachable for every real result. The plan's "show key in the write ack" is delivered by the `get` view only. Cost: to deliver it for `create`, add `status:"ok"` to create results (a result-shape change, the operator's call).
11. Minors ride to E4c-2: scripting.md `d["id"]` teaching, `librarian.md` "use id for stable references", the worktree test oracle name, the "no active project" wording from the CLI.

## Items for the operator

- **Concurrent cold CLI reads fail `database is locked`** (bug `docs/issues/2026-11-19-concurrent-cold-doc-reads-on-one-checkout-fail-with-database-is-locked.md`): N=5 release 3 of 15 runs, N=8 3 of 8, warm none; each cold process builds the index itself and `DELETE FROM checkout` (`build.rs:467`) waits past `BUSY_TIMEOUT_MS` (5000). Hooks run the CLI, so this is real exposure once the branch reaches a released binary. Remedy options: single-flight build per checkout, longer busy timeout, a CLI retry. Not decided.
- **`doc link --json` and `doc augment --json` change from the string `"ok"` to an object** `{status, abs_path, rel_path}` (R6; no consumer found in this repository or the companion repository).
- **Bug filed:** `docs/issues/2026-11-20-scope-umbrella-cannot-find-an-umbrella-the-project-declares-only-in-its-own-workspace-toml.md` (the server refuses a local-only umbrella too).
- **Bug filed:** `docs/issues/2026-11-20-the-human-doc-find-table-is-unreachable-because-infer-shape-needs-total-and-find-returns-count.md` (R10).
- **p50 byte margin is 7 B** (12,237 of 12,244). The next byte added to § Artifact Model moves it.
- **Timing gap:** E4a/E4b-1 measured 1.8 s refresh and 5-18 s cold; the Task 4 probe measures 0.13 s and 5.5 s (release). Neither is a bound; the manual says so.
- The CLI now writes `<git root>/.codescout/derived.db` on first read and logs one INFO line to stderr. The companion plugin's hook timeouts were not checked (other repository).
- Peer notice 39 posted (lifecycle session's two pinned tests, box scripts, companion repository).

## Carried to E4c-2 and E5

E4c-2 (cutover window): remove `id`, `abs_path` and the other hex-id fields; companion hooks; `constitution_check`; `goal_aggregation`; `file-provenance.py`; the `append_entry` entry-token decision; the old-path `reindex` refusals; drop the `abs_path`/`id` fallbacks in the box scripts and `format.rs`. Deferred minors of each task are in the ledger text of the workspace (deleted at finish); the ones that matter are listed above.
