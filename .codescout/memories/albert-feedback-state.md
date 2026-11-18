# Albert's feedback: state at the end of the session of 2026-11-17

RESUME HERE. Ledger: `docs/trackers/ledgers/albert-feedback/` (key `albert-feedback`). The batches as received: `docs/trackers/albert-feedback/batch-2026-11-part1/` and `batch-2026-11-part2/` (sha256 of part 2: `cd6b908a…e593a`).

## Done (all on `experiments`, nothing pushed)
- Part 2 filed: 19 findings and one note in the ledger (`331d23d45`), 12 reproducing findings as bug files in `docs/issues/` (`65a586cb1`).
- Nine fixed, each with a test written first: A-004 index cancel, A-005 tree, A-006 remove warning, A-007 rename identifier check, A-008 rename sweep of edited files, A-009 CRLF, A-013 create_file slash, A-015 (four of five calls), A-102 activate hint. Code `7eab3a15d` (patch-id `f9c0fb70b38f`), trackers `74852f747` and `48b166e07`.
- Gate green on the final state in a worktree (python 1842, fmt, clippy x2, nextest 11193 and 11291). Checked live on server build `60382d8d6`, except the `running_elsewhere` answer of A-004 (no second process held the lock).
- The worktree `albert-fixes-20261117` and its branch are removed.

## Open, in `docs/issues/` unless noted
- A-014 `semantic_search`: no clamp for `limit=1000`, `limit=0` gives an opaque `stack search failed: hybrid_query`, no score in results.
- A-101 `activate` says `indexed` while `status` says `behind`.
- A-017 batch: references summary shows the shown subset as the count, memory recall scores are flat, memory read of a missing topic lists all topics, `doc create` on a collection re-injects the flat-tracker guide.
- A-011 (languages `[]` removes `references`, `call_graph`, `symbol_at`): reproduced three times, including at server start from a worktree directory. Issue `2026-11-17-activating-a-project-with-no-detected-languages-…`.
- NEW: `2026-11-17-in-a-worktree-session-doc-update-by-a-listed-id-writes-the-worktree-copy-under-a-new-id`.
- Ledger entries still `open` with a re-check note: A-010 (not reproduced), A-012 (not reproduced with a non-temp directory; the temp-directory explanation is untested), A-103, A-104 (not run), A-016 (partly).
- Left on purpose: `read_file` with a negative `start_line` reads it as absent; a test pins it. Needs a design decision before a message change.
- A-007: the post-edit parse guard for rename was not added.
- The ten subagent leads in the smoke test note are not filed as findings; reproduce first.

## How to continue
1. Pick from the list above. A-014 and A-101 are small; A-011 needs a look at how the tool list is built.
2. Work in a worktree off the local HEAD (`git worktree add .worktrees/<name> -b fix/<name> HEAD`), not `origin`. `EnterWorktree` branches from `origin`, so enter by path.
3. Lessons from this session, so they are not paid for twice:
   - The `EnterWorktree` hook named another worktree to activate (`e4b-scout-20261117`). Check the path against the one you entered.
   - Activating a worktree gives `languages: []` and the three LSP tools vanish (A-011). Use `grep` and `symbols`.
   - In a worktree session `doc(update)` by an id from `find` writes the worktree's copy under a new id. Compare the id in the answer, and check `git status` in both checkouts.
   - `gate.sh` formatting lane says `ownership-refused` for files written with `workspace=` pins. In your own worktree run the narrow `rustfmt --edition 2021 <files>` it prints, then check that the diff touches only your lines.
   - `git add <directory>` is refused as a blanket add. Name files, or use a glob that expands to files.
   - An old test can pin the bug (`tree_nonexistent_path_errors` asserted the empty listing). Read a test that you change, not only its name.
