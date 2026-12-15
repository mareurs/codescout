# SDD ledger — plan: /home/marius/work/claude/codescout/.worktrees/nested-collections/docs/superpowers/plans/2026-12-15-nested-collections.md

Worktree: .worktrees/nested-collections, branch feat/nested-collections, BASE 2deac19ff.
Spec: the bug 2026-12-15-a-box-cannot-hold-a-folder-of-collections-an-address-has-one (decisions A1-A4), reachable.
Execution: operator (via Broca b4c360c8) chose subagent-driven.
Commit trailer: Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>

## Pre-flight table

| Pair / task | Produces vs consumes | Finding |
|---|---|---|
| T1 -> T2 | CollectionPath, RESERVED_SEGMENTS vs place/key/box_folder | consistent |
| T1+T2 -> T3 | new types vs 27 error sites | tree compiles only after T3; plan says one commit |
| T2 -> T6 | collection_addresses lists nested collections vs check needs them | consistent |
| T1 -> T4 | is_within/ends_with/leaf vs resolve/aim/route_add | consistent |
| T4 -> T5 | resolve/aim vs new/mv | consistent |
| T5 -> T6 | new refuses the shapes check reports | consistent (T6 fixtures are hand-written) |
| T4 route_add signature change vs callers write.rs:448/897 | call sites change in T4 | covered by T4 files list |
| T1 own text | tests vs code | OK; Step 2 says not runnable alone (honest) |
| T2 own text | tests vs code | OK |
| T3 own text | rules vs sites | OK |
| T4 own text | tests vs interfaces | OK |
| T5 own text | tests vs interfaces | OK |
| T6 own text | tests vs interfaces | OK |
| T7 own text | Step 2 e2e "PASS if 1-6 right" (not red-first) | acceptable: it is an integration test |

## Rulings

Ruling: branch is feat/nested-collections, not probe/nested-collections as Global Constraints says — the probe branch had no unique commits and was recreated from experiments HEAD, probe edit reverted — nothing lost if wrong.
Ruling: Tasks 1-3 dispatch as ONE implementer unit and ONE review — the tree builds only when all three land (plan says so) — costs a larger review package.
Ruling: Task 7 Step 6 (claude-plugins repo) is NOT executed — it writes outside the working copy and needs the operator's go-ahead — reported at the end.
Ruling: implementers on sonnet; reviewers on opus (user's global CLAUDE.md: escalate task reviews to Opus; reviewer loads codescout-companion:reconnaissance and buddy:architecture-snow-lion) — cost.

## Progress

Tasks 1-3: dispatched implementer agent a1f1aac2cc62a422f (sonnet), BASE 2deac19ff, report task-1-3-report.md.
Tasks 1-3: implementer DONE_WITH_CONCERNS, commit 6bddf411f (31 files). Concerns: 8 old tests changed (two-level-only model); read_docs lenient-mode tweak; read_collection_dir still reads nested collections below a loaded one (carry to T4/T6); hint texts printing a nested path as a bare target resolve only after T4 suffix matching (decisions.rs, get_table.rs, Judged.live_targets); lib test tools::onboarding phases failed once in a full run, passed alone (check at gate).
Tasks 1-3: reviewer a4817135a9cdd30c5: spec compliant; quality Needs fixes (2 Important, 0 Critical). Fix loop round 1 follows.
Task 1-3: minor (deferred): Address::readme_key vs key_of disagree for a two-level collection named `files` (box check T6 should report it).
Task 1-3: minor (deferred -> T4): hints printing a nested path as a bare target (get_table.rs:83-90, doctor.rs:3570, judge holder in check.rs:410 remedy) must print address.to_string() for a path of more than one segment, else `evals/cm` may read as <box>/<path> of a box named evals.
Task 1-3: minor (deferred -> T6): read_collection_dir loads nested collections into the outer tree; end.rs:110 readiness and cli/hot_view.rs:125 count their problems against the outer collection (collection inside a collection is forbidden; T6 reports it).
Task 1-3: minor (deferred): stale comment collection/tests.rs:673; new.rs door_input says "collection name" for a reserved group segment (say group); a_backslash_path_places_as_a_slash_path should also assert Some(Ok(_)).

Tasks 1-3: fix round 1/5 dispatched (2 Important: mv readme removal, doc create collection-in-collection); implementer commit 0c875c130 (DONE_WITH_CONCERNS: mv keeps box readme even when the moved collection is the group's only one; Task 5 must update test moving_the_only_collection_of_a_group_keeps_the_box_readme and own the empty-group cleanup). Re-reviewer a56d89941ec43be8f (sonnet) on review-6bddf411f..0c875c130.diff.
Minor (deferred): READMES_AT create_lifecycle.rs:369 does not mention group depth. Tasks 1-3: complete (commits 2deac19ff..0c875c130, review clean after fix round 1). NEXT: Task 4, BASE 0c875c130.
Task 4: implementer a51cabc7cc7a24953 DONE_WITH_CONCERNS commit 5d660de7a (BASE 0c875c130). Concerns: no e2e CLI run (T7 covers); 2 tests changed; added collection_targets leaf/full printing and Address::hint_target(); full lib run had 1 flake a_doc_read_takes_no_checkout_lock (passes alone; check at gate).
Task 4: reviewer a3888d4a4728f015d: spec compliant, Approved, 0 Critical/Important.
Task 4: minor (deferred): names.rs:640 stale mutation comment; hint_target call sites (judge.rs:96, doctor box_key_of, get_table.rs:83/89, decisions.rs:179/220/233) have no nested test; collection_targets/hint_target with a one-key path print a bare leaf that may equal a box key (pre-existing weakness; "shared" test could also consider box_keys); timeline.rs:947 label calls a nested path "box".
Task 4: complete (commits 0c875c130..5d660de7a, review clean). NEXT: Task 5, BASE 5d660de7a.
Task 5: implementer adbc94ab5ad45f979 DONE_WITH_CONCERNS commit a03f01629 (BASE 5d660de7a). Concerns: empty state/<box>/<group> folders remain; mv non-resumable between rename and group removal; added readme_key_refusal in new.rs shared with mv (mv had no collision check); extracted collection_above from create_lifecycle.rs.
Task 5: reviewer af9f4cb41da4bca19: spec compliant, Approved, 0 Critical/Important.
Task 5: minor (deferred): (1) no test pins the depth-2 case of top_goes (stub box with a/b/cm and a/keep; move a/b/cm out; box readme must stay); (2) empty .codescout/box/state/<box>/<group>/ folders stay after a nested move and make `box missing:` noise in root views (open.rs:851-876); cheap fix: remove_dir state-side group folders in apply; (3) box stub removed even when a group remove_dir failed (mv.rs apply); (4) mv.rs module doc "a run that stops is finished by running it again" overclaims; (5) dry run prints "empty folder removed" though apply swallows a failed remove_dir; (6) readme_key_refusal `other != address` only matters for box new.
Task 5: complete (commits 5d660de7a..a03f01629, review clean). NEXT: Task 6, BASE a03f01629.
Task 6: implementer abab434dce1f6370b DONE commit f5a1c0bfd (BASE a03f01629), only check.rs +164. Third finding added (reserved 'files'/'scripts' folder segment, text: {dir} uses "files", a folder name reserved for a box's support files: move it by hand). Concerns: findings repeat in the check of every collection party; reserved folder in a box with no other collection reported by no check; field name 'layout' chosen.
Task 6: reviewer affc2d7b13dfad5ee: spec compliant, Approved, 0 Critical/Important.
Task 6: minor (deferred): the `break` in the reserved-folder walk (check.rs:425) has no test (check l/l/inner with l/l/files/e/readme.md fixture); three-level nesting: middle collection does not report its direct child (converges after fixing the first); box-level reserved folder repeats once per collection of the box (matches box_shadowed practice); root check (root.rs:482) runs findings only for the root ledger, so layout findings of other boxes never appear repo-wide (follow-up candidate); O(n^2) readme_key compare per check; two mutation comments in tests are inexact.
Task 6: complete (commits a03f01629..f5a1c0bfd, review clean). NEXT: Task 7, BASE f5a1c0bfd. Ruling: the implementer of T7 does NOT run ./scripts/gate.sh (long); the controller runs it once after T7 via run_in_background.
Task 7: implementer acdc2b2c9217eafa8 DONE_WITH_CONCERNS commit 4e5ced410 (BASE f5a1c0bfd). Step 6 (claude-plugins) skipped per ruling. Spec had no 'Within B, the layout' heading: Amendments bullet added in ## Approaches. e2e test dispatch helper mirrors run's make/write/mv/read branches only; scratch consumer and open view of a group not exercised. Also changed clap help in src/main.rs and mod.rs module doc.
Task 7: reviewer a81f4b35fe5df5d57: spec compliant, Approved, 0 Critical/Important.
Task 7: minor (deferred): measure.py:47 lost a newline (SUPPORT_FOLDERS = {...}# The address of the root ledger... comment joined to the wrong line); box-readme skip (len(folders) < 2) not pinned by a test; mod.rs:1751 `find zebra` has no out.code == 0 assert; spec § Layout (L219-240) has no pointer to the amendment (file convention: top `> Note (date)` line at L11).
Task 7: complete (commits f5a1c0bfd..4e5ced410, review clean). Gate run 1 started in background by the controller: log gate-1.log in the workspace. NEXT: final whole-branch review after the gate result.
Final review a87d27d0557699dbc: Ready to merge: With fixes. Gate run 1 (4e5ced410): fmt, clippy, Python light (3433 passed) green; 2 integration tests red in tests/cli_box.rs (a_collection_the_door_would_refuse_is_refused_before_anything_is_written: needle is the old door text, new box-new refusal names the address; names_that_are_not_plain_are_not_done_through_the_binary: l/l/l is valid now).
Final fix wave dispatched: agent a61e7ea318d98fbde (sonnet), BASE 4e5ced410, ONE commit: G1 the two cli_box tests; G2 three Python guards scan only two levels (scripts/python-tests.py:32, tests/test_box_verbs_have_tests.py:37, tests/test_box_verbs_write_only_through_the_door.py:27); G3 src/cli/py/codescout.py helper refuses nested collection; G4 box-level `files` folder placed as collection and created by MCP door; G5 measure.py:47 newline, collection_addresses/grown_boxes skip box `scripts`, box-readme skip test, find zebra exit assert.
Final review: other minors triaged SHIP (see final review report; kept in the deferred lists above). Final review minors (new): Minor 5 open.rs missing_boxes compares segments()[0] only; Minor 6 src/map/gather.rs:91 BoxRow.key = full path so well-known keys (bugs, adr) match only by template for nested; Minor 7 MCP doc create collection="harness/evals" (a group) is NotFound; Minor 8 stale comments roles.rs:15, names.rs:120, timeline.rs:947.
Final fix wave: re-reviewer a83fa3fb517c4ccb5 on review-4e5ced410..ffb838011.diff: G1-G5 all ADDRESSED, no new Critical/Important. Fix commit ffb838011.
Final fix wave: minor (deferred): scripts/box_scripts_folders.py:15 never enters a folder named `tests` at any depth (my dispatch asked for the skip); a collection or group named `tests` has verbs that escape the three guards (walk_collections skips only scripts/files); the scripts-under-tests case is already covered because the walk never enters `scripts`, so dropping the `tests` skip is the better rule. One condition has two remedy texts: door/tree/librarian say "use another name", box check reserved_folders says "move it by hand". `_target(collection="cm")` for nested harness/evals/cm still builds harness/cm (leaf-only is not a suffix). Controller verified the main checkout is clean (the fix agent's accidental edit there was restored).
Gate run 2 (ffb838011) started in background: gate-2.log.
