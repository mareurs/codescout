# SDD ledger — plan: docs/superpowers/plans/2026-12-12-collection-scripts-index.md

Archived 2026-12-12. The task briefs are slices of the committed plan and are not archived; the file name has a plan prefix because the document key of `progress.md` is taken by the archive of an earlier plan.

Ruling: work stays on `experiments` (the repo's integration branch, where spec and plan are committed; CLAUDE.md: commit own finished work at once in the shared checkout) — a side branch would split the shared index — cost if wrong: a revert of up to 4 commits.
Pre-flight: Task 1 -> Task 2: produces script_index::problems(root,&Address)->Vec<String>, Task 2 consumes it: consistent.
Pre-flight: Task 1 -> Task 3: produces script_index::summary(root,&Address)->Option<(String,usize)>, Task 3 consumes it: consistent.
Task 1: complete (commits e3ea276..c36790e, tests: cargo test --lib script_index → exit 0 — 9 passed)
Task 2: complete (commits c36790e..d7ea3a7, tests: cargo test --lib boxes::check → exit 0 — 80 passed)
Task 3: complete (commits d7ea3a7..baf49cf, tests: cargo test --lib boxes::open → exit 0 — 66 passed)
Task 4: complete (commits baf49cf..442980c, tests: ./scripts/gate.sh → exit 0)
Final: Ruling: review Important 1 (a collection with non-verb scripts and no index now fails check; fury/measures goes red until it has an index) — the approved design lists "scripts and no index" as a finding and the idea entry asks for it; the spec Constraints sentence "nothing may break" meant that scripts/ stays tolerated by place() and check, so I reword it, and the notice to external consumer says check is red until the index exists — cost if wrong: red `box check` in repositories with unindexed .ts/.sh helpers until they add an index.
Final: re-graded review finding 9 (skeleton/root-index.md:28 still states the old scripts/ rule; it ships into every repo's docs/boxes/index.md) from Minor to Important — CLAUDE.md "Prompt Surface Consistency" asks the same change to update agent-facing text.
Final: minor (deferred): `./` prefix in an index name is half-accepted (script_index.rs listed/problems compare literally).
Final: minor (deferred): a file name with a backtick yields a finding that cannot be fixed.
Final: minor (deferred): duplicates, verbs and data files in the index are accepted silently and inflate the open-view count (it counts lines, not scripts).
Final: minor (deferred): a UTF-8 BOM or a `*`/`+` bullet makes an index line invisible (Iron Law 6, lenient).
Final: minor (deferred): scripts_in follows symlinks (metadata, not symlink_metadata); stat only, no read, no panic.
Final: minor (deferred): check.rs second JSON shape (extra.is_some()) has "scripts_index" mis-indented and no test.
Final: minor (deferred): harness.md sentence omits the fourth finding (index not read) and that <n> counts lines.
Final: fixed review Important 2 (containment test could not fail) — an_index_may_name_a_file_in_a_subfolder RED with stays_inside mutated to `true` (panicked at script_index.rs:235), GREEN after restore; gate green (FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0 PYTHON_LIGHT=0).
Final: fixed review finding 9 (skeleton/root-index.md) — the_index_text_teaches_the_scripts_index RED (skeleton.rs:276) → GREEN, root-index.md 2095 of 2200 bytes; cargo test --lib boxes:: 1369/1369.
Final: step 7 notice to external consumer NOT sent — about 11 live sessions in the external consumer repo and the entry does not name which one owns it; left to the operator.
