# SDD ledger — plan: docs/superpowers/plans/2026-12-13-prompt-surface-segments.md

Spec: docs/superpowers/specs/2026-12-13-prompt-surface-segments-design.md (reachable, binding).
Branch: experiments (shared checkout, commit by path; no worktree — project rule).
Models: impl T1-4 sonnet, T5-7 sonnet; reviewers opus (CLAUDE.md: load codescout-companion:reconnaissance; + buddy:architecture-snow-lion on T1,T2,T4).

## Pre-flight table
| Pair / task | Finding |
|---|---|
| T1 -> T2 | T1 produces extract_surface/strip/marker_lines/is_marker_line; T2 consumes. T1 moves 10 source.rs tests while source.rs still owns extract_surface until T2: fine. |
| T1 -> T3 | segments/strip consumed by T3. ok |
| T1 -> T4 | segment_text/SegmentLookup/is_segment_name consumed by T4. ok |
| T2 / T3 both touch src/prompts/mod.rs? | T2 no (source.rs only); T3 yes. ok |
| T3 -> T5-7 | SEGMENTED + stripped! consumed. T3 tests pass vacuously until T5 (plan says so). ruling: accept. |
| T4 -> T5-7 | anchor form used by re-anchor step 5 only for `--reaffirm`; hash rule unchanged. ok |
| T5-7 step 5 vs heading anchors | heading_text (anchor/mod.rs:332) does NOT back off over @seg, so a heading anchor on section A includes the next section's @seg line. Spec §Existing anchors rules this: hash rule unchanged, re-anchor in marker commits. Known cost: renaming a marker later drifts the previous heading's anchor. |
| each task self-consistency | T1 tests<->interfaces ok; T2 files<->tests ok (tests/build_rs probe + test_build_git_dirty noted); T3 line numbers in mod.rs are approximate (implementer greps); T4 ok. |
Ruling: line numbers in the plan are hints; implementers locate by symbol/grep — cost if wrong: none.
Ruling: no worktree — CLAUDE.md mandates shared-checkout commits by path; peers commit in the same tree. cost: a peer's staged files could sweep in; mitigated by `git commit -- <paths>`.
Task 1: dispatched implementer a9bac93a133178b59 (sonnet), BASE=9329a435101257f90b0ea12be4dfa7abc2956eca
Task 1: impl DONE_WITH_CONCERNS commit e15f504de (parent 07fdac3c4; peers' commits sit between my BASE and it, so the review diff uses 07fdac3c4). 
Ruling: plan said "move ten tests"; the named range holds 7. 3 stay in source.rs (they use SOURCE/crate::, would put crate:: into the build.rs-included file; Task 2 rewrites them anyway). cost if wrong: none.
Task 1: review (opus) = Needs fixes. Important#1: segments() returns Ok when an @end/@surface line sits mid-text (breaks spec "every byte lies in exactly one segment"). -> fix round 1.
Task 1: minor (deferred): `<!-- @seg -->` (empty name), `<!-- @seg a-->`, `<!--@seg a -->` are not markers, never stripped nor flagged — consider Seg("") -> BadName (leniency rule).
Task 1: minor (deferred): no test for final marker line without newline, nor segments() with @end on line 1; BadName message omits digits.
Task 1: carry into Task 2 dispatch: build.rs includes prompt_markers via #[path] but uses few items -> dead_code warnings under clippy -D warnings; likely needs #[allow(dead_code)] on that mod.
Task 1: fix round 1/5 (1 addressed, 0 open; commits e15f504de..4b6bf79d5)
Task 1: complete (commits 07fdac3c4..4b6bf79d5, review clean after 1 fix round)
Task 1 interface note: segments() now also rejects a trailing @end in the text; callers pass the slice (extract_surface excludes its markers).
Task 2: dispatched implementer aa86ab59f30ea2d4e (sonnet), BASE=4b6bf79d53cd01f311ef03720e84b8b78b97f96f
Task 2: impl DONE commit 0790774b3 (parent 4b6bf79d5); reviewer ac83db0acaf3c873b (opus) dispatched. Controller todo: re-anchor plan+spec anchors on removed symbols (build.rs#extract_surface, source.rs#extract_surface, section_edit.rs#extract_surface_markers) after review; README L15/L56 + attribution.rs:578 comment mention extract_surface copies -> check at Task 8.
Task 2: review (opus) = Needs fixes. Important#1: insert_before and remove on section N+1 still split the @seg run from its heading (section_edit.rs ~:286, ~:344-349); spec ~L138-141 says the run starts the next section. -> fix round 1.
Task 2: minor (deferred -> Task 8 / final review): (a) *_byte_for_byte tests in source.rs now compare a function with itself (reword or delete; real guard = snapshot tests mod.rs ~4708/4713); (b) gate text "would drop N surface marker(s)" section_edit.rs:153 + comments :136-143, :372 name only @surface/@end -> "prompt marker(s)"; (c) is_seg_marker_line prefix duplicated vs prompt_markers is_seg closure -> expose one pub fn; (d) marker run belongs to no section for read_file heading= (headings.rs:146-150) / scoped edit — document; (e) stale refs: README rule 8 (~L56 "substring find"), README L15, attribution.rs:578 "hand-copied", test name extract_surface_markers_ignores_marker_shaped_text_in_prose (tests.rs:2477).
Task 2: fix round 1/5 (1 addressed, 0 open; commits 0790774b3..158a16e36)
Task 2: complete (commits 4b6bf79d5..158a16e36, review clean after 1 fix round)
Controller todo (end): plan+spec anchors on removed symbols (build.rs#extract_surface, source.rs#extract_surface now a re-export, section_edit.rs#extract_surface_markers) need re-pointing; Task 2 minors (a)-(e) above -> Task 8 / final review.
Task 2 interface note: section_edit.rs has seg_run_start(lines, floor, idx) + is_seg_marker_line; prompt_markers.rs has a private is_seg closure (duplicate, minor c).
Task 3: dispatched implementer a0559cb7a1740befb (sonnet), BASE=158a16e36026a1c70d0cbc720dbf8fccf9597092
Task 3: impl DONE commit 9b8f267fa; unwrapped in-scope reads: disk-path reads in tests (no_advertising_text_names_a_non_public_guide, guides dir walks, tests/doc_tool_refs.rs:446) — scan source text not shipped bytes.
Task 3: review (opus) = Needs fixes. Important#1: scripts/marker-only-diff.py:71 passes everything under color.ui=always / color.diff=always (no --no-color; also add --no-textconv) -> tautological. -> fix round 1.
Ruling: fold Task 3 Minors 1-3 (python marker rule vs Rust `<!-- @seg -->` overlap; splitlines() vs split("\n"); binary diff passes) into the same fix dispatch — same 60-line script and same test file, all are ways the check passes when it should fail; re-review covers them. Cost if wrong: slightly larger fix diff.
Task 3: minor (deferred -> final review): (4) guard does not pin doc://librarian-guide call site (server.rs:3348) — add librarian.md via static_doc_sources to the no-@seg guard; (5) opener statics duplicate the strip expression instead of the macro; (6) scripts/probe_guide_section_use.py:154 reads guides raw from disk — will see @seg lines after Task 5 (measurement probe, not shipped).
Task 3: fix round 1/5 (4 addressed, 0 open; commits 9b8f267fa..9cee10a53)
Task 3: complete (commits 158a16e36..9cee10a53, review clean after 1 fix round)
Task 3 interface: macro crate::prompts::stripped!(include_str!(..)) -> &'static str; SEGMENTED const (empty) in src/prompts/mod.rs tests; scripts/marker-only-diff.py exit 0/1/2 (mode-only change exits 0).
Task 4: dispatched implementer a61ec2cdee59e9611 (sonnet), BASE=52d7f9f6a214c853768bfde0a864331e903604a5
Task 4: impl DONE commit f396f9e12 (parent 47024e038859a373a7f01e8c0aa5f413ce13da29); reviewer to dispatch. note: cut returns segment slice as-is (heading cuts have no trailing newline); hash normalises.
Task 4: review (opus) = Approved, 0 Critical/Important.
Task 4: complete (commits 47024e038..f396f9e12, review clean)
Task 4: minor (deferred -> Task 8 dispatch): (1) parsers-over-a-namespace law: BadForm/SegmentNotFound text must say a heading whose text starts with `@` cannot be anchored by name (anchor the file instead) [docs/conventions/parsers-over-a-namespace.md]; (2) stale 3-form doc comments src/memory/intent/boxes.rs:316,454,851; (3) anchor_gate.rs:351 SegmentNotFound arm untested; (4) no anchor-level test for a segment ending at @end/@surface, nor canonicalisation of `a.md# @x` / `a.md#@x#y`.
Task 4 interface: AnchorTarget::Segment{path,name} Display path#@name; AnchorError::SegmentNotFound{name}/SegmentAmbiguous{name,lines}.
Task 5: dispatched implementer a144fa164ad13f3a6 (sonnet), BASE=f396f9e125ead85f4e592433d362b82cd55d1476; brief = task-567-brief.md (plan groups T5-7; task-brief script cannot find them)
Task 5: impl DONE commits 2c752fbe1 (segments, 80 insertions 0 deletions — controller re-verified: only `+<!-- @seg name -->` lines in the 5 prompt files) + d39cdfca2 (re-anchor 4 docs). 
Task 5 interface change: SEGMENTED is now `fn segmented() -> Vec<(&'static str, &'static str)>` in src/prompts/mod.rs tests (const impossible: extract_surface not const; whole source.md fails segments() because of @surface/@end). Tasks 6-7 append to its vec![]; Task 8 test reads segmented().
Task 5 notes: `box reaffirm` takes reason on stdin (`--text reason -`); memories/*.anchors.toml for architecture/conventions anchor source.md with hashes that already differed (not touched); two context-map entries cite stale "lines 1-31 / 33-80".
Task 5: review (opus) = Approved, 0 Critical/Important.
Task 5: complete (commits f396f9e12..d39cdfca2, review clean)
Task 5: minor (deferred): (1) stale prose line citations after markers: context-engineering/context-map entries "every-mcp-client-reads-server-instructions" L20 ("lines 1-31" -> 1-47), "the-onboarding-agent-reads-onboarding-prompt" L19 ("33-80" -> 49-114), "a-session-reads-the-text-of-its-opening-guide" L20 ("line 3" -> 4); context-engineering/claude-patterns entries (a-description-names-the-tool..., a-limit-of-the-environment..., the-description-says-who-will-see..., the-final-output-has-a-contract..., a-guide-caps-the-thinking...) cite source.md:6-10, :6, :14, :65 and iron-laws-detail.md:24. Do ONE sweep after Tasks 5-7. (2) no test checks name uniqueness across both source.md surfaces (anchor source.md#@x would be Ambiguous) -> add in Task 8. (3) labels in segmented() are free strings, not tied to include_str! path (macro would close it) -> final review. (4) iron-laws-detail names: run-command-* vs iron-law-run-command-* inconsistent. (5) plan text still says SEGMENTED const at plan L132,137,195,206 -> tell T6-7 implementers: append to segmented(); fix plan text in Task 8 housekeeping. (6) heading-bearing segments in source.md (iron-law-full-read, quickref-know-name, deeper-guidance-box) — project 2 note.
Ruling: stale-citation sweep and plan-text edit are controller/doc housekeeping done once after Task 7 (before Task 8 dispatch), not per task.
Task 6: dispatched implementer ace037962b2724c98 (sonnet), BASE=d39cdfca2502ab3505294d7facd5a6de59f43db7
Task 6: review (sonnet) = Approved, 0 Critical/Important. complete (commits d39cdfca2..016ca8811)
Task 6: minor (deferred): librarian.md family prefix body-editing-surfaces vs body-edit-* (cosmetic rename); two dense paragraphs kept whole (event-log-text-twin-documents 21 lines, opted-in-checkout-resolution 19). Left alone: spec 2026-11-23-one-tracker-model-design.md (other anchors stale at HEAD, human decision); 2 context-map entries suspect before the task.
Task 7: dispatched implementer a6f20ca5b6026b4ce (sonnet), BASE=016ca8811fb480e0a5eb3df85b74bdc568955412
Task 7: review (sonnet) = Approved, 0 Critical/Important. complete (commits 016ca8811..78a0ee506). segmented() now holds all 15 in-scope labels.
Task 7: minor (deferred): workspace-state.md pinning-per-call-workspace / unpinned-concurrent-use-unsupported share no prefix; progressive-disclosure buffer-internals-reading-makes-no-buffer 17-line mixed paragraph. Left: spec 2026-11-09-progressive-disclosure-split-by-tool-design.md (SECTION_WAIVERS drift real).
Ruling: split the remaining work in two dispatches. Task 8a = code/test cleanup of deferred minors worth doing: T4-1 namespace-law message for `@heading`, T2-b gate text "prompt marker(s)", T2-c dedupe seg-prefix helper, T2-a reword byte_for_byte tests, T4-3/4 tests (gate arm, anchor on @end-slice, canonicalisation), T5-2 uniqueness test across source.md, T2-e stale refs (attribution.rs:578, test name). Task 8 = plan text (README Segments, scope test, readmes, plan SEGMENTED text, re-point plan/spec anchors, stale line-citation sweep T5-1, gate). Skipped to final review: T1 `<!-- @seg -->` lenient, T3 minors 4-6, T5-3 label macro, family-prefix cosmetics.
Task 8a: dispatched implementer a89d3db8193633178 (sonnet), BASE=78a0ee50609b7781337ad354e60b33b5bd60280d; no brief file (inline). Brief of record = the 7 items in the dispatch.
Task 8a: review (sonnet) = Approved, 0 Critical/Important. complete (commits 4e9940459..2359470d4)
Task 8a: minor (deferred): SegmentNotFound Display appends the `@heading` hint to every missing-segment error (token cost); find_lost_surface_markers keeps "surface" in its name; source.rs byte tests share the parser functions with the code under test (snapshots cover).
Task 8: dispatched implementer a15367c850fa9d32d (sonnet), BASE=bf480e4cf96386582a99fa28ef88ef843c4eef56 (gate run by controller afterwards, background)
Task 8: impl DONE commits 0aa4fbd1b, 621e4fc72, cb99d4f8d (scope test, README ## Segments, template readme, plan Outcome + plan/spec anchors re-pointed, 8 citation edits). Implementer found: the "indent a marker example by four spaces" advice in plan/spec/README was WRONG (is_marker_line trims, so an indented marker is a marker) -> README/plan/parser doc now say: quote the example inline with other text on its line.
Task 8: concerns carried: 2 context-map entries still suspect (a-model-reads-a-guide-and-its-hint-after-the-first-tool-call, every-session-reads-an-opening-guide-in-the-trailing-block) — anchors on mod.rs symbols changed by Task 3; need read-and-reaffirm; prompt-hamsa eval entry citing source.md:8-10 left as dated measurement; docs/boxes/context-engineering/context-map/readme.md has no ## Anchors section (box renders from template).
Controller: full gate started in background (@bg_00000097) on HEAD cb99d4f8d at dispatch of final review; final reviewer a93e05754f148f50c (opus).
Final review (opus) = Needs fixes: 3 Important (I1 doc://librarian-guide (server.rs static_doc_sources) not in the no-@seg guard though README says "every shipped text"; I2 scripts/probe_guide_section_use.py measures raw bytes incl. markers (up to 26% high); I3 branch-left drift: 2 context-map entries (topic_body, openers) + project-2 graph spec anchors parse_target and context-map template readme) + minors.
Ruling: ONE fix wave (fix-loop rules): fix I1-I3 and cheap minors M4 (near-miss `<!--...@seg` lines flagged in segmented() texts + holds_seg_marker), M5 (README sentence: heading/whole-file anchors hash raw text incl. next @seg; prefer #@segment), M6 (scope test closed under addition: surfaces from @surface lines of SOURCE, every src/prompts/*.md except README.md/memory-templates.md), M7 (label macro), M11 (digits in BadName/BadForm wording). 
Ruling: NOT fixed now: M8 rename run-command-* -> iron-law-run-command-* in iron-laws-detail.md (do it at project-2 start; changes marker lines of a prompt file and drifts its anchors); M9 keep the @heading hint on SegmentNotFound (law "say so at the refusal site"; 8a review approved; cost: extra tokens on a missing-segment error only); M10 stale 3-form comments boxes.rs; M12 spec example markers; T1 minors.
Gate: full gate (@bg_00000097) started before the fix wave; must be re-run on the final tree.
Gate (pre-fix-wave tree): GREEN — python 3054 passed/7 skipped; FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0; 668 s. Must be re-run on the final tree after the fix wave (fixer ab8ad61dbbaa76368 dispatched, BASE=cecdf11df02fd67b8e606c7d6e51dc7c5b2df921).
Fix wave: fixer ab8ad61dbbaa76368 DONE commits ebe72cc4f 15e6ed999 91bf5942b 23f62f502 (I1,I2,I3,M4-M7,M11). Gate re-run started on HEAD 23f62f502; scoped re-review dispatched.
Fix wave re-review (sonnet) = All findings addressed, no new Critical/Important breakage. Waiting on full gate /home/marius/.cache/cc-tmp/codescout-bg-s7QTIp.log (HEAD 23f62f502).
