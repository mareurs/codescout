# Albert's feedback: state at the end of the session of 2026-11-18

RESUME HERE. Ledger: `docs/trackers/ledgers/albert-feedback/` (key `albert-feedback`). The batches as received: `docs/trackers/albert-feedback/batch-2026-11-part1/` and `batch-2026-11-part2/` (sha256 of part 2: `cd6b908a…e593a`). Everything below is on `experiments`, nothing pushed.

## Done and verified live
- Session of 2026-11-17: nine fixes (A-004 index cancel, A-005 tree, A-006 remove warning, A-007 rename identifier check, A-008 rename sweep, A-009 CRLF, A-013 create_file slash, A-015 four of five calls, A-102 activate hint). Code `7eab3a15d`.
- A-101 activate vs status index state: fixed `c97d074f9`, archived. Both calls give the same `behind`, `behind_commits`, SHAs.
- A-014 `semantic_search` (archived): `limit=0` refused, `limit>100` lowered with `limit_note` (`8e245c66e`, gate fix `8e4b0dac3`); score only when it measures relevance, else `score_note` (`b7f76f30b`); the cause behind a failed stack query (`b5fb604f2`). The compact text now shows `limit_note`, `score_note` and row scores.
- `offset` bug (archived): `offset` is read, a window `offset + limit` above 500 is refused (`8fd2213b8`, `462c53195`). Live: `limit=6` equals `limit=3` pages 0 and 1 in order.
- A-011 languages `[]` removes `references`, `call_graph`, `symbol_at` (archived): `config.project.languages` is detected from the files when the config has no `languages` key (`26a96f121`, `src/config/detected_languages.rs`). Live: a worktree activation lists languages, and `symbols` and `references` answer.
- `detail_level` on `semantic_search` (archived, id `dfe3f6aafed6449d`): refused by name when present and not null, and removed from the schema (`6ddae3902`, `src/tools/semantic/detail_level.rs`). Live: `detail_level="full"` gives "'detail_level' is not a parameter of semantic_search". The scan test `every_schema_property_is_named_beyond_the_schema` covers this tool only. `symbols`, `references` and `tree` read `detail_level` through `OutputGuard` (read in the code, not run live), so they are not members of the bug.

## Open
- No test over all tools that every `input_schema` property is read by `call`. `call_graph` reads `detail_level` by hand; not checked that it honours every value its schema lists.
- A-017 batch: references summary shows the shown subset as the count, memory recall scores are flat, memory read of a missing topic lists all topics, `doc create` on a collection re-injects the flat-tracker guide.
- `2026-11-17-in-a-worktree-session-doc-update-by-a-listed-id-writes-the-worktree-copy-under-a-new-id`.
- Ledger entries still `open` with a re-check note: A-010, A-012, A-103, A-104, A-016 (partly).
- Left on purpose: `read_file` with a negative `start_line` reads it as absent (a test pins it). A-007 post-edit parse guard for rename.
- Unexplained, not investigated: why a full gate was green on `8e245c66e` while `tests/result_caps.rs` was red there.
- The one-off `rustc` exit 2 of 2026-11-18 (`--no-default-features` lane) has the same shape as the `detail_level` gate failure, which is now explained: `earlyoom` (pid 1566, `--prefer rustc|cargo|clippy-driver|rust-analyzer`) sent SIGTERM to `rustc` and `clippy-driver` under memory pressure (`journalctl -g earlyoom`, about twenty kills in 15 minutes, swap full). The earlier event was not checked in the journal, so that link is a hypothesis.
- The shared-checkout commit guard marked paths I had written as another session's three times (twice after a `git add` that timed out, once with no timeout). What cleared it: `git restore --staged` then `git add` on those paths only, after reading the staged diff. Not filed as a bug.

## How to continue
1. Work in a worktree off local `experiments` (`git worktree add .worktrees/<name> -b fix/<name> experiments`), not `origin`. Pin calls with `workspace=<abs path>`. New functions go in a NEW file: `edit_file` refuses text with a `fn` definition; use `edit_code` (`action=remove`, `symbol=`) to delete a function.
2. TDD: write the tests with a no-op stub, watch them fail for the right reason, then implement. A stub that makes some tests pass is fine; name them as boundary tests.
3. Before a gate, run `free -m` and read `available`. The gate skips its RAM tier under 12288M, and `earlyoom` kills `rustc` and `clippy-driver` of every session. A gate that ends with `could not compile` and `signal 15` is a kill, not a code error: confirm in `journalctl -g earlyoom`, wait until `available` is above 12 GB, and run the whole gate again. A lane that did not finish is not green.
4. `./scripts/gate.sh` in the worktree (about 10 minutes). `rustfmt --edition 2021 <files>` on your own files first: the commit hook refuses non-formatted bytes and an unsorted `mod` list. Removing a test can leave a double blank line.
5. `git rebase experiments`, check `git diff --stat <old-base> experiments` for code that landed. If only markdown landed, compare `git show <sha> | git patch-id --stable` before and after the rebase. Then `git merge --ff-only` in the main checkout.
6. `./scripts/rb.sh`, the operator types `/mcp`, then verify live (`workspace(status)` shows `git_sha`) and only then archive the bug: `doc update` with Fix provenance (`closed` goes in `extra`, not in the patch top level), `doc move`, re-point the citations, `git add` both halves, commit by pathspec.
7. While linked worktrees exist, a `doc` write is blocked until you pass `workspace=<abs path>` or replay with `doc(ack="@ack_…")`. A first `doc move` returns the guide and does not run; send it again.
8. `scripts/worktree-remove.sh` refuses while a rust-analyzer mux started by your own activation holds the worktree. Check with `ss -xp` that the only client is your own session, then `--stop`.
9. A longer schema description can break `server::tests::tool_surface_under_budget` (57574 chars). Shorten it before raising the budget.
