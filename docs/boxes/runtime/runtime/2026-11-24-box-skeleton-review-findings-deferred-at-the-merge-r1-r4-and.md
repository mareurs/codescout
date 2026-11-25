---
kind: entry
status: open
title: 'Box skeleton: review findings deferred at the merge (R1-R4 and eight Minors)'
created: 2026-11-24
entry_kind: residual
log:
- '2026-11-24 open created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
- '2026-11-25 edited:topics codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
topics:
- box-templates
---

Merged 2e3a33c52 (branch feat/box-skeleton-20261124, tip 9ac380dc3) on the operator's word, with the follow-up not done. The gate on 9ac380dc3 was red on one inherited test (every_ledger_append_entry_recipe_is_one_the_code_accepts, fixed upstream in 1c154ef35); the gate on the merged tree is the next entry of the handoff.

Open, from the last re-review: R1 to R4 are DONE in 9a8ba6483 (merged 566b1d0c5, gate green on the branch): the add line carries `-f` under an ignored folder, the worktree comment and the one-part tests exist, the worktree line says what the step does. Their old text, kept for the record:
- R1 (Important, real): when a made path sits under an ignored folder (docs/ in .gitignore), the printed ignored-path line says `git add -f -- <path>`, and the plain `skeleton: git add ...` line after it still exits 1 ("paths are ignored") though it stages the rest. Fix, about five lines in `skeleton.rs`: print `git add -f --` in the add line when a made path is under an ignored folder.
- R2 (Minor): the comment at tests/cli_box.rs near 9179 claims that forcing `index_missing = true` kills `a_skeleton_in_a_linked_worktree_is_silent_when_the_main_checkout_has_it`; it does not. A test that would: the worktree has the skeleton committed and main lacks it on disk.
- R3 (Minor): no test has a main checkout with only one of the two parts (`&&` to `||` in `index_and_ledger_exist` survives).
- R4 (Minor): the worktree line says "a box write is refused here"; `box new` has no such refusal. Say: the skeleton step makes nothing in a linked worktree.

Deferred from the task reviews: M3 the worktree test checks a prefix; M4 a symlinked `.codescout` is followed; M5 `Refusal.key_space_hint` is dropped from the ledger line; M6a the Missing predicate is written twice (open.rs); M6b the ledger loads twice per bare call; M7 a ledger that can never be made (refused checkout) costs an open_ctx on every bare call (MEASURED 2026-11-25, isolated state, 3 runs: 0.093 s against 0.061 s for a healthy call, so about 30 ms; the claimed 5 s write-lock wait needs a peer holding the lock at that moment and was not reproduced; no fix wanted); N4 the position of the skeleton lines is not asserted; N6 the two-calls test is a smoke test.

Also: the first bare call that makes the ledger writes one call:doc usage row through the door, as box new does. claude-plugins c98b1ba already made the export skill show the skeleton lines.
