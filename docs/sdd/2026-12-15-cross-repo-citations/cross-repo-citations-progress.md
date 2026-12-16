# SDD ledger — plan: docs/superpowers/plans/2026-12-15-cross-repo-citations.md

Worktree: .worktrees/cross-repo-citations, branch feat/cross-repo-citations, from experiments e4007bfac.
Spec: docs/superpowers/specs/2026-12-15-cross-repo-citations-design.md (77c95f4f7). Decisions by the operator via Broca (code b4c360c8): option (b) read-only, note not error when the target is not served.

## Pre-flight table

| Pair / task | Produces vs consumes | Found |
|---|---|---|
| T1-T2 (foreign.rs) | T1 Foreign{conn,repo_name,commit_sha}; T2 lookup takes &Connection | consistent |
| T1-T4 | Resolved::Served holds Foreign | consistent |
| T2-T4 | judge uses lookup + head_sha | consistent |
| T3-T4 | find_named(name, roots, limits)->NamedReport{found,bounded_by}; locate consumes .found | find_named has no this_git_root, so it can return this repo itself; plan T4 says locate never returns it |
| T4-T5 | Resolved, Verdict{NoKey{at,current}..} consumed by check.rs line formats | consistent |
| T5-T6 | T6 binary test needs T5 | plan T6 step 2 expects FAIL before T5 merged; T5 is done by then |
| T1 | tests vs code | consistent (NotServed texts match the asserted words) |
| T2 | tests vs code | key fixtures: builder probes real keys first, as the plan says |
| T3 | refactor of scan_with | existing tests are the net; behaviour of scan unchanged |
| T4 | files | scan_roots_for lives in src/tools/onboarding.rs, a layer above librarian; builder verifies it is not cfg-gated |
| T5 | files | Findings struct literal may be built outside findings(); builder greps |
| T6 | files | prompt surface list found by grep at execution |

## Rulings

Ruling: locate filters out this checkout's own root (canonical) and its main checkout — find_named takes no this_git_root and plan T4 mandates "never returned" — a citation of the own repo name is judged in T5 before locate, so the filter is a guard only — cost if wrong: a self-cite resolves to itself.
Ruling: T6 step 2 expects PASS at once (T1-T5 are in the worktree); the implementer proves the no-write assertion can fail by temporarily switching foreign::open to mode=ro, seeing the listing assertion fail, and reverting — cost if wrong: a test that cannot fail.
Ruling: a NoRepo finding after a bounded scan (depth, dirs or deadline) stays a finding as planned; umbrella members are found without a scan — parked as a deferred minor, decide at final review — cost if wrong: a false exit 1 for a non-umbrella repo on a slow disk.

## Deferred minors

- T1 minor (deferred, fold into T2 since it edits foreign.rs): `open_immutable` gives "index could not be read" for a relative git_root (`Url::from_file_path` fails): make the path absolute with `std::path::absolute` first.
- T1 minor (deferred, fold into T2): in `rows_still_in_the_wal_are_not_seen` assert the UPDATE touched 1 row; `listing` should also include the mtime of the `.codescout` directory itself.
- T1 minor (deferred, fold into T2): module doc says the view is "the last checkpointed commit"; SQLite can return torn rows silently while the other checkout checkpoints. Add one line to the doc.
- T1 minor (accepted): dead_code warnings in the non-test build until Tasks 2 and 4 call `open`; clippy -D warnings runs at the gate only. No #[allow] left.
- T1 minor (not planned): a symlinked derived.db reads as "not a derived index".

## Tasks
Task 1: dispatched (sonnet, agent a4e69a107ba31015a), BASE e4007bfac
Task 1: implemented (commit e2ac48dd8, DONE, 8 tests green, derived:: 485 green); review dispatched (opus, agent a10bc4a0ddad595fe)
Ruling: a torn read of a foreign index is possible while its owner checkpoints (SQLite gives wrong rows silently with immutable=1); the spec assumed NotServed — in Task 4, `judge` confirms a NoKey or NoToken by opening the index a second time and looking up again before it says NoKey/NoToken; a differing second answer is returned as NotServed("index changed while it was read") — cost if wrong: one more open per missing citation.
Task 1: complete (commits e4007bfac..e2ac48dd8, review clean, 5 minors parked/folded)
Task 2: dispatched (sonnet, agent a387e40c6e7914afe), BASE e2ac48dd8; carries T1 minors 1-3
Ruling: the spec and plan say the problem table holds `key_collision`; verified at derived/build.rs:1303 the problem kind is `duplicate_key` (key_collision is an edge kind only) — the code uses duplicate_key; the spec text is corrected at the end (final doc commit) — cost if wrong: none, code is right.
Task 2: implemented (commit 2681b0a35, DONE_WITH_CONCERNS: only the key_collision text fix, 16 foreign tests, derived:: 493 green; T1 minors 1-3 done); review dispatching
Task 2: review (opus a7ffcf3fa4898314f): spec compliant, 1 Important (token owned through owner_key not found), 5 minors
Ruling: foreign::lookup resolves `[[repo/key:TOKEN]]` as the home resolver does (identity/index.rs:337-364): candidates are the document that holds the key (if it defines the token) plus every document whose `owner_key` is that key and that defines the token; 0 = NoToken, 1 = Found, 2+ = AmbiguousToken (a new `Lookup::AmbiguousToken`, and in Task 4 a `Verdict::AmbiguousToken`, in Task 5 a finding line "names an entry that two documents of <repo> define") — the spec said "token in that document", which would make a citation that works at home a false finding abroad — cost if wrong: one more variant to carry through Tasks 4 and 5.
Task 2: minor (folded into fix round 1): the relative-path test reads the cwd and can race under cargo test (add #[serial_test::serial] or test_child); the test module's own head_sha copy hides the production one.
Task 2: minor (to Task 4): module doc promises "a second read confirms" a missing answer; Task 4's judge must do it (see the T1 ruling).
Task 2: minor (dropped): a token defined twice in one document is Found; the home resolver also counts a document once (`tokens.contains`), so they agree.
Task 2: minor (final doc commit): spec says key_collision for the problem table; it is duplicate_key; also add the owner_key token rule to the spec.
Task 2: fix round 1/5 dispatched (commit e30fe58b1: owner-key tokens + 2 minors; 20 foreign tests, derived:: 497 green); scoped re-review running (opus a83e08e8bf63f8b70)
Task 2: minor (deferred): no test pins the GROUP BY "counted once" rule for one document that defines a token at two headings (would be AmbiguousToken if GROUP BY were dropped; home says Found); add an owned document with `## F-1` twice, assert Found.
Task 2: complete (commits e2ac48dd8..e30fe58b1, fix round 1/5 all addressed, 1 minor parked)
Task 3: dispatched (sonnet, agent a147338e429ec8a23), BASE e30fe58b1
Task 3: implemented (commit 37e3a080d, DONE, checkouts module 25 old + 6 new green); review dispatching
Task 3: review (opus a2dff67500a905dde): scan unchanged (line by line), 1 Important (a checkout with no .codescout/project.toml is never found), 5 minors
Ruling: find_named takes a visited directory as a candidate when it holds `.codescout/project.toml` (as scan) OR it is a git root (`<dir>/.git` exists) that holds `.codescout/repo.toml`; scan is unchanged — verified .gitignore:17 ignores /.codescout/project.toml, so a fresh clone or worktree has none while repo.toml is committed; the brief said "each project, as visit_project" and the spec said "any other checkout named R" — the spec rules — cost if wrong: a few more directories read.
Ruling (replaces the earlier deferred NoRepo minor): in Task 4, `Resolved::NoRepo` is returned only when the scan was exhaustive (`bounded_by == None`); a bounded scan with nothing found is `Resolved::NotServed("the scan of <folders> stopped at its limit; <repo> was not found")` (a note, not a finding), and the NoRepo text names the folders examined (negative result names its scope) — cost if wrong: a real typo in a repo name becomes a note when a scan is bounded.
Task 3: minor (folded into fix round 1): no test pins the merge of the walk's `unreadable` into ScanReport (add a scan test with a missing root); the depth test uses max_depth 2 with slack (use ScanLimits::default()).
Task 3: minor (deferred): the "returned once" test cannot fail from the `judged` set alone (dedup also removes it); add a symlinked-root case or drop judged.
Task 3: minor (to Task 4): linked worktree and its main checkout can both be found; Task 4 dedups after mapping to main checkout.
Task 3: fix round 1/5 dispatched (commit 6026c45d2; checkouts 33 green); scoped re-review running
Task 3: complete (commits e30fe58b1..6026c45d2, fix round 1/5 all addressed, 1 minor parked, 2 carried to Task 4)
Task 3: observation: walk_projects skips hidden dirs, so a worktree under .worktrees/ inside a scanned root is not found; Task 4 must not assume it (a linked worktree of an umbrella member maps to its main checkout).
Task 4: dispatched (opus, agent a2239677cfe1817f8), BASE 6026c45d2; carries rulings: self-root filter, second-read confirm (injectable), AmbiguousToken, NoRepo only when scan exhaustive, worktree->main dedupe
Task 4: implemented (commit da8d9b046, DONE_WITH_CONCERNS; 20 new tests, derived::foreign 39, derived:: 516, identity:: 165 green)
Ruling (amends the NoRepo ruling): a scan bounded only by `Depth` still examined the whole depth-limited set, so it counts as exhaustive: `Resolved::NoRepo` is returned when `bounded_by` is `None` or `Some(Depth)`; only `Some(Dirs)` or `Some(Deadline)` gives the bounded `NotServed`; the NoRepo text (Task 5) names the scan depth — the implementer reported that with `Depth` counted as a bound a misspelled repo name would almost never be a finding — cost if wrong: a real repo deeper than the scan depth reads as a missing name; the umbrella route has no such limit.
Ruling: a citing linked worktree scans from its main checkout (implementer deviation, accepted — otherwise the scan root is `<main>/.worktrees` and no sibling is found).
Task 4: minor (deferred): foreign.rs is 1074 lines (358 code, 716 tests); consider moving tests to foreign/tests.rs at the final review.
Task 4: minor (accepted): the scan skips `target` and `node_modules`; a checkout there is found only as an umbrella member.
Task 4: review (opus ac1a4e397830e7012): rulings 1,2,3,5,6 and the no-write property met; 1 Important (foreign.rs:214 counts a Depth-only bound as non-exhaustive, against the amended ruling 4), 6 minors
Ruling: fold into fix round 1 the minors that touch the same code: (2) move `scan_roots_for` from tools/onboarding.rs into identity/checkouts.rs beside find_named (onboarding imports it) — removes a librarian -> tools import; (3) delete `locate` (only tests call it; tests use `locate_within`) — no #[allow]; (4) `Verdict::NoKey`/`NoToken` also carry `head: Option<String>` (Task 5 words "index is at X, HEAD is Y"); (6) add tests: an ambiguous answer is confirmed too; `Resolved::NoRepo` gives `Verdict::NoRepo` through judge; drop the unreachable `Lookup::Found => Verdict::Ok` arm.
Task 4: minor (to Task 5): resolve_repo once per repository name per check (cache by name), one head_sha per repository is cheap; Foreign.repo_name may stay unread: use it or remove it; the final gate's clippy -D warnings must pass with no dead_code.
Task 4: minor (deferred): foreign.rs 1074 lines (716 tests): split tests to a sibling file at the final review if wanted.
Task 4: fix round 1/5 done (commit 351d51190; foreign 43, derived 520, identity 165, onboarding 74 green); scoped re-review running
Task 4: complete (commits 6026c45d2..351d51190, fix round 1/5 all addressed, minors parked)
Task 4: minor (final doc fix): src/librarian/workspace.rs:58 comment still mentions scan_roots_for as living in onboarding; it now lives in identity/checkouts.rs.
Task 5: dispatched (opus, agent ae7b406b64f63755f), BASE 351d51190; decisions carried: self-name not foreign, cache Resolved per repo name, workspace read only when a foreign citation exists, injectable loader, exact line formats, no dead_code left
Task 5: implemented (commit 188a5a641, DONE_WITH_CONCERNS: check.rs ~3390 lines, prompt/bug text left to Task 6; check 98, derived 520, identity 165, cli_box 374 green; Foreign.repo_name removed); review dispatching
Task 5: review (opus a255c57a15e66d2f8): all 7 decisions met, no Critical/Important, Approved
Task 5: minor (deferred, final fix wave): (a) the same citation twice in one entry gives two identical finding lines: dedupe identical finding strings; (b) untested branches: head None -> "HEAD is unreadable", LIBRARIAN_WORKSPACE set but empty, a home with no repo.toml; (c) wording: "[[target/zzz]] holds no document" has the citation as the subject: use `names no document <key> of <repo> (at <sha7>)` and `names no entry <TOKEN> in <key> of <repo> (at <sha7>)`; (d) an ABSENT default workspace.toml is normal on a machine with no umbrella: absent file = no note, unreadable or malformed = the note (lenient, token economy).
Task 5: minor (final doc fix): spec/plan constraint "one foreign::open per repository per check" must read: one resolve and one open per repository per check; a missing or ambiguous answer is confirmed by a second read (ruled in T1/T4).
Task 5: observation: ~27 files under docs/boxes hold [[repo/key]] citations; box check of those collections now resolves other repositories; Task 6 runs the built binary on them and reports new findings/notes.
Task 5: minor (deferred): check.rs ~3390 lines; the block at check.rs:674-873 + mod cross_repo_tests could move to check/cross_repo.rs.
Task 5: complete (commits 351d51190..188a5a641, review clean, minors parked)
Task 6: dispatched (sonnet, agent a4ff108cbc65aef11), BASE 188a5a641; e2e test + real-world read-only run + scope doc + prompt line + bug text + spec corrections
Task 6: implemented (commits 8f53e6d6f, 3adfc60c4; DONE_WITH_CONCERNS; e2e passes, mutations fail it; cli_box 375, check 98). Real-world run: 7 collections of the main checkout, 5 findings, all `[[research/...]] names no checkout called research` (2 in knowledge/reference, 3 in runtime/work-streams): legacy memory-topic spellings, real under the grammar. No prompt line added: no surface lists what box check reports; `## Citing` of the box guide is a prompt-text-to-box segment.
Task 6: review (opus a75dfb8f788fc20ab): test, scope text, spec corrections true against the code; 1 Important (bug Summary line 17 still says "writes no edge and no finding"), 5 minors
Ruling: fold into fix round 1: the Important; minor 1 (e2e: put `target` in a SEPARATE tempdir so the umbrella file is load-bearing); minor 2 (spec: drop "committed"; the code tests the working-tree file); minor 3 (add one sentence to `.codescout/harness.md` beside line 58, which already lists what check reports — it is a prompt surface the box CLI prints); minor 5 (bug bullet wording); minor 6 (remove the stale "Left to the builder" bullets).
Task 6: observation (for the final report): the real-world run exercised only NoRepo (5x `[[research/...]]`, legacy memory-topic spellings in 2 knowledge/reference and 3 runtime/work-streams entries, real findings); no served foreign index was opened on real data: the read-only claim rests on the e2e test.
Task 6: fix round 1/5 done (commit 0d93abd37; cli_box 375 green); scoped re-review running
Task 6: minor (final wave): tests/cli_box.rs ~15753 comment "The other repository `target`, beside it" is stale (it is in a separate tempdir): drop "beside it"; harness.md:58 tighter: "a repository that is not served, or a key missing from an index older than its HEAD, is a note, and a key missing from an index at HEAD is a finding".
Task 6: complete (commits 188a5a641..0d93abd37, fix round 1/5 all addressed, minors to the final wave)
All 6 tasks complete. Next: final whole-branch review (opus), one fix wave, gate, merge decision with the operator.
Final: gate running in background on 0d93abd37 (log scratchpad/gate-cross-repo-1.log, /home/marius/.cache/cc-tmp/codescout-bg-5UUhyb.log); final whole-branch review dispatched (opus a0eab0f75ce56b533), MERGE_BASE e4007bfac, HEAD 0d93abd37
Final review (opus a0eab0f75ce56b533): no Critical/Important; "with fixes". Wave list: planned minors + reviewer Minors 1 (Ambiguous* only a finding when the index is current, else a note), 2 (run find_named lazily: only when no umbrella candidate is served), 4 (workspace path through LibrarianEnv::from_env, not a second reader; decide empty-value before its test), 10 (bug text first Suggested-fix bullet: "write an edge" clause), and the 5 real `[[research/...]]` citations (knowledge/reference x2, runtime/work-streams x3: rewrite to the current memory form or file them, so the two collections are not red after merge).
Final review: can wait / follow-up: Minor 3 (torn read hardening: stat re-check, cache head_sha per repo), 5 (NoRepo line wording/tokens), 6 (own name absent), 7 (scope line grows on every check), 8 (move locate_within/umbrella_members/main_checkout to identity/checkouts.rs; split check.rs and foreign.rs tests), 9 (two checkouts declaring one name: note).
Gate run 1 (on 0d93abd37): nextest FAIL `inline_gates::only_the_reader_uses_the_checkouts_catalog_path`: foreign.rs names `derived_catalog_in` in production; allowlist in tests/inline_gates.rs lacks it. Fix in the wave: add `src/librarian/derived/foreign.rs` to the allowlist with a doc line (the read-only opener of another checkout's index; reads no catalog beyond `open`/`lookup`). The gate's remaining steps are still running; read the whole log before the wave.
Final: gate run 1 = only inline_gates::only_the_reader_uses_the_checkouts_catalog_path red (both lanes); python, fmt, clippy green. Final fix wave dispatched to implementer a4ff108cbc65aef11 (items A-I: allowlist, texts+dedupe, ambiguity gated by freshness, lazy scan, one workspace-path reader, coverage tests, docs, the 5 research citations). After it: ONE scoped re-review (FIX_BASE 0d93abd37), then gate run 2.
Ruling: the 5 `[[research/...]]` citations are rewritten in this branch (not left red after merge); cost if wrong: a box text edit in two collections, reversible by git.
Final fix wave done (fd928639c, 6dab72964, a7e188307; DONE_WITH_CONCERNS): deviations: F4 removed a test that could not fail (comment instead); H: no memory citation form exists, so 5 research/ citations became code spans via box edit; 3 remain in dropped (terminal) entries, unread by check. Empty LIBRARIAN_WORKSPACE = empty path as the server reads it (note, no fallback). Next: scoped re-review + gate run 2.
Final fix wave re-review (opus ae5eb4ffcbae22da8): A-H all addressed, no new Critical/Important. No second wave (skill rule): residual minors parked.
minor (deferred): foreign.rs:7-11 module doc presents the second read as covering the crash-torn file; it covers only a checkpoint in progress; a file left torn by a crash stays wrong until its owner reopens (the residual). Reword.
minor (deferred): foreign.rs:238 `locate_within` is #[cfg(test)] only; the order/dedupe tests (foreign.rs ~892, 901, 939, 1023) test that helper, not `resolve_with`; production order (umbrella before scan; skip a scanned root that is an umbrella root) is pinned only through the two D tests. Move the order tests onto `resolve_with`.
minor (deferred): empty LIBRARIAN_WORKSPACE note reads "reading : No such file..." (empty path inside); notes count duplicate citations that findings dedupe; harness.md sentence does not say NoRepo is a finding; own-name-absent / scope-line growth / NoRepo wording (earlier list); check.rs and foreign.rs splits; locate_within/umbrella_members to identity/checkouts.rs; torn-read hardening (stat re-check, cache head_sha); two checkouts declaring one name; plan text keeps the old finding texts (historic).
Ruling: no second fix wave for these minors (skill: one wave only); cost if wrong: a misleading module-doc sentence and weaker order tests until a follow-up.
