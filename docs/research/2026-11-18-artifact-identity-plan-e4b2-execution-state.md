---
id: '1623454a80f8da4c'
kind: research
status: draft
title: Plan E4b-2 — execution state
owners:
- marius
---

# Plan E4b-2 — execution state (2026-11-19)

**LANDED 2026-11-19 at the operator's word** ("you can land it"): `integration/identity-e4-e8-20261117` fast-forwarded `d00e57297` to `c93e1abf9` (the branch tip `472f10728` plus a clean merge of `experiments`, which was 274 commits ahead). Gate on exactly `c93e1abf9`: FMT, CLIPPY, LEAN, DEFAULT, Python all 0 (481 s); before it, `tool_surface_under_budget` and `result_caps` (71) passed on the merged tree. Worktree removed, branch `feat/e4b2-readers-20261118` deleted after `merge-base --is-ancestor`. Nothing pushed. Per the Q4 ruling E4 stays on the integration branch until the cutover window; `experiments` does not carry it. The text below was written before the landing: "Branch tip `b794b85c3`" is now `472f10728` (the soft-limit commit) and the merge is `c93e1abf9`.

Plan: `docs/superpowers/plans/2026-11-18-artifact-identity-plan-e4b2-event-and-history-readers.md` (doc id `cd358ef660194c23`). Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Executed subagent-driven on branch `feat/e4b2-readers-20261118` in worktree `.worktrees/e4b2-readers-20261118`, base `d00e57297` (tip of `integration/identity-e4-e8-20261117` after E4b-1). Branch tip: `b794b85c3`. **Nothing is pushed or landed.** Landing, and the R14 decision below, need the operator's word.

## Where the work is

All 12 tasks are complete and reviewed. The whole-branch Opus review said "ready to merge with fixes"; one fix wave ran and a scoped re-review found all nine items addressed. The full gate is green on `b794b85c3` (FMT, CLIPPY, LEAN, DEFAULT and Python all exit 0; 476 s; RAM tier, no ENOSPC; the earlier Task 12 gate needed the disk tier once after a RAM-tier "No space left on device"). **One plan limit is missed (R14, below), and the plan says a miss stops the plan.**

## Commit chain (base `d00e57297`)

| Task | Subject | Commits |
|---|---|---|
| 1 | Derived-path foundations | `f14317aaf`, `f85009b6d` |
| 2 | `at_commit` (cutoff, documents at a commit) | `784713796`, `6b7e268e7` |
| 3 | `with_subject` two-hop helper | `883756ba3`, `3744be094` |
| 4 | `event_list` and `get` events from sections | `f1ee02e35`, `978384a9d` |
| 5 | `graph` | `9d440b600`, `7c5579608` |
| 6 | `state_at` | `ce6dc4145`, `baef61ee9` |
| 7 | fan-out (`read_members`) | `8cf494984` |
| 8 | `doc(find)` derived page | `37680117e` |
| 9 | umbrella and all scopes | `9d64fd79b`, fix `2aa0fcce0` |
| 10 | `widen_to_umbrella` and the prompt paragraphs | `f75284244`, fix `5959677bc` |
| 11 | `workspace_state_at` at the cutoff | `416da3bd4`, fix `5330e6699` |
| 12 | timings, manual, PROBES | `81df35c3d`, `f63706563`, cap-class fix `0a054798e` |
| final wave | review fixes | `980cf5b9b`, `b794b85c3` |

## R14 — one plan limit is missed

**Operator decision, 2026-11-19: the R14 limits are soft targets.** "let them be soft limits and we'll measure later and optimize, for now lets continue." A miss is printed as `SOFT MISS` and recorded in PROBES; it does not fail `measure_reader_timings` and does not stop the plan. The optimisation (a first-parent index in the derived index, E5) waits for a later measurement. The text below stays as the record of the numbers and the options.

Release build, `/dev/shm`, 3 runs of 7 timed calls, a fresh clone of the branch tip (8,278 first-parent commits). Every original R14 case held in every run (event_list 44–48 ms of 100; graph depth 3 about 85 ms of 200; state_at by commit at `HEAD~2000` 112–117 ms of 150, worst 129; state_at by timestamp 88–94 ms of 400; workspace_state_at project 1.25–1.44 s of 2.5 s and umbrella of three 1.28–1.86 s of 6 s; find repo about 54 ms of 150; find umbrella of three 89–93 ms of 400). Cold clones that fit before the answer turns partial: 16–17 on a 64-thread machine with a 30 s budget; the result is all or nothing near the edge.

The whole-branch review added two cases the plan's fixture did not have. They miss:

| Case | Limit | Median | Worst |
|---|---|---|---|
| state_at by commit, near the root | 150 ms | 283 ms | 299 ms |
| state_at by commit, commit of a merged side branch | 150 ms | 223 ms | 231 ms |
| state_at by timestamp, near the root | 400 ms | 224 ms | 231 ms (ok) |
| workspace_state_at project, near-root / side-branch commit | 2.5 s | 293 ms / 1.39 s | ok |

Cause: one first-parent walk over this history costs about 170–220 ms by itself (about 25 µs per step: a `commit.parent(0)` lookup and parse each time). A by-commit call still makes two walks (the reachability check `graph_descendant_of` and the position walk). The final wave removed the object-database scan and the second walk on the timestamp path, which is all the controller allowed without changing limits.

`measure_reader_timings` now asserts on a miss, so a bare `--ignored` run with `CODESCOUT_MEASURE_REPO` set fails on these two cases. It is `#[ignore]`d, so the gate is unaffected.

Options for the operator (reviewer's sketch, not built):

1. **Accept and re-base R14** on these two cases (a limit of about 300 ms by commit), recording that the numbers scale with first-parent depth.
2. **Cheap partial fix:** walk the first-parent line first. A hit proves reachability and gives the position, so `graph_descendant_of` is not needed there. That takes the near-root by-commit case to about one walk (about 224 ms). It does not get under 150 ms, and the side-branch case already makes one walk.
3. **Structural fix (E5, with the history work):** store the first-parent line (sha → `walk_pos`) in the derived index when `history::walk` builds it, so `cutoff_position` is one indexed lookup and a miss means "off the line". Or a `Revwalk` with `simplify_first_parent()` over a commit-graph file (unmeasured).

Recommendation: option 3 in E5, and option 1 now with the measured numbers written into the manual, because a by-commit `state_at` at 300 ms is not user-visible harm and the plan's limits were set on the plan's fixture, not on a deep history.

## Rulings made (all of them; each with cost if wrong)

1. Operator "go" 2026-11-18 on the four open items: R5, R1, R9, R6 stand as written in the plan.
2. Task 2: a directory or submodule at a `.md` path is `NotADocument("not a regular file")` while the scan lists nothing. Plan-mandated by the brief's own test name. Cost: none.
3. Task 3: `DERIVED_READ_ACTIONS` starts as `["get"]`; each of Tasks 4–6 adds its own action in the commit where the tool calls `with_subject`. Plan amended. Cost: none.
4. Task 4: proceed with R5 as written. A repository shows no events between committing the `.gitignore` line and committing the exported events; the manual orders the steps (export first). Cost: events vanish in that window.
5. Task 4: the derived `get` sets freshness `Superseded` when status is `superseded`. Cost: none.
6. Task 5: `graph` edges dedupe on `(src, dst, rel)`, first in `ord`. Cost: none.
7. Task 6, A: `entry_log_at(repo, cutoff, rel_path)` reads entry logs; `state_from_parsed` takes the log as a parameter. B: the cutoff's history position is a first-parent walk from `HEAD`; a side-branch cutoff uses the newest row with `committed_at * 1000 <= time_ms`. C: two freshness notes ("history is bounded", "no history row at or before the cutoff"). D: the log is read from the `HEAD` blob, falling back to the cutoff blob. Cost if wrong: small.
8. Task 9: the `git init` hint for members without git is Task 9's, as a runtime hint, not a prompt surface (my earlier brief gave it to Task 10 by mistake). Cost: one extra hint key.
9. Task 10: `widen_to_umbrella.members` is the number of entries in the umbrella's members, counted without any git read. Cost: the manual would state another meaning (it states this one).
10. Task 11: `as_of` on the derived path is the cutoff commit's committer time in ms plus `as_of_commit`; the old path keeps echoing the caller. Cost: a caller comparing `as_of` with its own timestamp sees the commit time.
11. Task 11: the umbrella order is `(repo, rel_path)`, cap 200 by that order. Cost: a different 200 over 200 documents.
12. Task 11: a document absent from the current index has `freshness_now: "unknown"`, `present_now: false`, `freshness_changed: true`. Cost: one additive key.
13. Task 11 (implementer's, adopted): the umbrella cutoff is resolved in the session's own checkout first; other members read their newest first-parent commit at or before that time; new `cutoffs` list; a member with no commit that early is `failed` and the answer is partial. Cost: umbrella callers see a field the spec did not name; the asymmetry with the own checkout (which refuses the whole call) is a ledgered minor.
14. Task 11 (implementer's, adopted): `entry_log_at` only for documents that are entries in the cutoff blob; up to 200 `freshness_now` lookups per member; refusal order on derived contexts is scope before cutoff. Cost: small.
15. Task 12: gate red on three unclassified cap constants was treated as a spec gap (Step 3 requires green) and fixed before the review. Cost: none.
16. Final wave: one fresh Opus fix agent, nine items, no second wave.
17. Final wave, I4: `include_archived` filters on the status the item reports (entry log first, then frontmatter), not on the cutoff-blob frontmatter. This overrides R13's literal reading, because R6 defines an entry's status at the cutoff as the log status. Cost: an entry the log archives but the frontmatter leaves open drops out of the default list.
18. Final wave, I1: fix the prefix lookup and the timestamp double walk; add near-root and side-branch cases; on a miss, stop and report, do not change limits. Cost: this R14 stop.
19. Final wave, I2: fix both flaky tests with fixed commit times. Bug filed `396097a09e7ccda1` (open until landing).

Departures from the spec or plan that the operator may veto: R9 (umbrella members come from `workspace.toml`, not the spec's name scan); `as_of` on the derived path (ruling 10); R5 (this repository carries the opt-in line with no exported events, so it shows no events on the derived path until the export is committed); no rename following in `state_at`; `superseded` comes from the status, not from a `superseded_by` event (this reverses an old-path bug where that event marks the superseding document).

## Deferred findings (the ledger is git-ignored; these are the keepers)

Fixed before this doc: the wall-clock flakes, the opt-in member naming, `include_archived`, the manual gaps, `tool_timeout_secs` wiring, PROBES omissions.

Can wait for E4c, E5 or E8:

- **Structure (E4c):** `query.rs` split and its `pub` surface; tests out of `workspace_state_at.rs` (about 450 production lines and 830 test lines inline) and the shared helpers (`mark_old_catalog`, `mark_partial`, `member_opener`) out of `find_derived.rs`, perhaps a `workspace_state_at_derived.rs`; `find_derived_tests` fixtures are `pub(crate)` and imported by another module's tests; `Read<T>` name clashes with `std::io::Read`; the naming rule is written twice (`derived_page_scoped` closure and `fanout::checkout_name`); `derived::{at_commit, fanout, guard}` import `tools::LibrarianRecoverableError`.
- **Cost (E5):** the `kinds` IN-list and statement cache; the `unresolved` SQL rebuilt per call; the two SELECTs in `edges_from`; the key space re-parsed per call; `get` loading every `reviewed` section; state computed for every document past the cap; `histories` loading all of `doc_history`; double `derived_checkout` per `get` (R15); synchronous git reads in `derived_members` on the async thread.
- **Races (E5):** `cutoff_position` walks from the current `HEAD`, not the indexed commit; `read_fresh` does not consult the in-flight registry; the registry is keyed by roots that are not canonicalized; the in-flight claim covers the read as well as the open, so a read over budget stays pending on every retry and `partial_hint` wrongly says the open is running.
- **Semantics (E4c):** `state_at` and `workspace_state_at` differ on the entry log for a document that became an entry later; no fallback when the `HEAD` file is no longer an entry; the own checkout refuses where another member is only failed; the top-level `as_of` can describe a member that went pending; a degenerate umbrella still gets `widen_to_umbrella`; unborn-`HEAD` and no-ignore-line members get no remedy text; the umbrella refusal names `cp.abs_path` (`scope.rs`); the umbrella `commit` cutoff resolves only in the session's own checkout.
- **Test gaps:** surviving mutations in `get` (Task 4 M-1); the `events_of` limit cap and the hex route of `graph` (Task 5); a packed repository, odd-length prefix and the author-time unit (Task 2, partly covered by the final wave); the 2 s pending test is thin under load (Task 9); the checkout-root tie-break (Task 9); the cold-call summary at repo scope (Task 8); `measure_reader_timings` passes with nothing measured when `CODESCOUT_MEASURE_REPO` is unset.
- **Wording (small):** `at_commit.rs` non-NotFound `exists_prefix` error text; PROBES "every document" overstates; the manual says "a hash from another member's history is refused", exact is "a hash not in this checkout's history".

Obsolete after the review: the `rel_prefix(..).unwrap_or_default()` widening (cannot happen), `documents_at` plain-string prefix risk, the store-mixing blocker, the name-dedupe undercount, `Answered.repo` dead code.

## Landing steps (only at the operator's word)

1. Decide R14 (options above).
2. Merge `experiments` into the branch. It is 244 commits ahead of the merge base and `scripts/gate.sh` gained 16 lines there. Gate the merged commit, not an earlier one: `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` (rerun with `CODESCOUT_GATE_RAM_SLOTS=0` if the RAM tier reports "No space left on device").
3. Before the full gate, run once on the merged tree: `server::tests::tool_surface_under_budget` (16 bytes of headroom), `a_p50_session_stays_under_the_committed_emission_byte_ceiling`, `cargo test --test result_caps` (experiments adds `file_page.rs` and `references_page.rs`), `tests/inline_gates.rs`, `tests/manual_toc.rs`, `tests/doc_tool_refs.rs`, the `tests/librarian/audit_doc_refs` corpus, the prompt tests in `src/prompts/mod.rs`, and a full compile (`ToolContext` is built field by field in some places).
4. `git fetch . <sha>:integration/identity-e4-e8-20261117`, then `scripts/worktree-remove.sh`, then `git branch -D` after `git merge-base --is-ancestor`.

## Open items for the operator

- ~~R14 decision~~ settled 2026-11-19: soft targets, optimise later (section above).
- The stray `/home/marius/.cache/cc-tmp/.git` turns tests red unless `TMPDIR=/dev/shm` is set.
- R9: umbrella members from `workspace.toml` (a departure from the spec's name scan).
- E8 duty: a project without git has no derived index; what the old catalog's removal means for it.
- RAM-tier headroom of the gate: a rerun failed with "No space left on device" once.
- Bug `396097a09e7ccda1` stays open until this branch lands.

## Process notes

- Per-task implementers ran targeted tests, not the full gate, so a `result_caps` red from Tasks 7 and 11 first showed at Task 12. For tasks that add constants, add `cargo test --test result_caps` to the verify list.
- Task briefs must say exactly what a count means (the `widen_to_umbrella.members` brief conflated two counts) and which task owns a hint text (the `git init` hint).
- The CLI (`codescout doc …`) stays on the old catalog until E4c; `status`, `context` (E4b-3) and semantic search (E5) are not in this plan.
