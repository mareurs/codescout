# Task 8 report

Commits: 0aa4fbd1b (test + README + parser header + template readme), 621e4fc72 (plan, spec, anchors), cb99d4f8d (8 box entries). `./scripts/gate.sh` not run (controller).

## A. segmented_covers_the_whole_scope
`src/prompts/mod.rs` tests: `scope_mismatches(scope, labels)` helper and `segmented_covers_the_whole_scope`. Scope = 3 fixed labels + every `*.md` of `src/prompts/guides/` listed at run time; compared both ways with `segmented()` labels, plus a duplicate-label length check.
Can fail, proved two ways: (1) inside the test, the helper runs over a synthetic scope/label pair and must report both a missing guide and a stray label; (2) a temporary `src/prompts/guides/zz-temp-mutation.md` (removed again) made the real test fail with "zz-temp-mutation.md is in scope and has no segments". Clean tree: pass.
Verification run: `--lib segmented_covers` pass; `--lib prompts:: markdown::prompt_markers` 215/215 pass; `--lib -E 'test(readme)|test(audit_doc)|test(doc_refs)'` 361/361 pass; clippy `--features local-embed` and `--no-default-features` (`-D warnings`) clean; `./bundled/fmt-mine.sh --check` clean.

## B. README
`src/prompts/README.md`: new `## Segments` (what a segment is, marker and name rule, full coverage with the two tests, size rule, no marker ships: `build.rs` + `stripped!` + guard test + `scripts/marker-only-diff.py`, anchor `path.md#@<segment>` in boxes and `codescout anchors`, `@`-heading cannot be anchored by name, examples of a marker, edit gate and the seg run before a heading). L15 now cites the one parser `src/markdown/prompt_markers.rs` (source.rs re-export). Rule 8's "substring find" parenthetical is replaced by the line-anchored rule. Each claim checked against `prompt_markers.rs`, `build.rs` (emit_prompt_surfaces), `stripped!` (mod.rs:23), `section_edit.rs` (find_lost_surface_markers, seg_run_start), `parse_target`.

**Deviation from the brief (real finding):** the brief, the plan (Review Focus 2) and `prompt_markers.rs`'s header said "indent a marker example by four spaces". That is false: `classify` trims the line, and the test `is_marker_line("  <!-- @seg a -->  ")` is true; indentation never hides a marker. README says: an example is quoted inline with other text on its line. I corrected the `prompt_markers.rs` module doc (comment only) and the plan's two mentions.

## C. Readmes
- `docs/boxes/context-engineering/context-map/readme.md` has no `## Anchors` section (only front matter, the title and one line); the box's open view renders the section from the template. Nothing to change there.
- `.codescout/box/templates/context-map/readme.md` § Anchors: added `--anchor path.md#@segment` with one sentence. `codescout box context-engineering/context-map check` shows no readme finding.
- Other readmes/templates that list anchor forms: `docs/boxes/knowledge/laws/readme.md:45` (`<path>` or `<path>#<symbol>`), `docs/boxes/quality/bugs/readme.md:76` (`path#symbol`), `.codescout/box/templates/adr/readme.md:37` (`path#symbol`). All are partial, symbol-oriented statements for code anchors, not lists of the doc forms (none names `path.md#heading` either); left unchanged.

## D. Plan text
`SEGMENTED` replaced by `segmented()` at the 5 places (incl. Files lines and Task 8 scope list "listed at run time"); the 2 "four spaces" mentions fixed; `## Outcome` appended (7 not 10 tests; `segments()` refuses mid-text @end/@surface; `is_seg_marker_line` shared; `insert_before`/`remove` seg run; heading anchors unchanged; `segmented()` fn; marker-only-diff hardening; anchor_gate SegmentNotFound; Tasks 5-7 one brief; marker examples; context-map readme finding; anchor re-pointing). Facts checked against code and task reports.

## E. Anchors (before -> after; all `fresh` now)
Plan:
- build.rs#emit_prompt_surfaces: changed -> reaffirmed (read: calls shared `extract_surface` + `strip_segment_markers`, prints rerun-if-changed for prompt_markers.rs; plan L91 describes exactly that)
- src/prompts/source.rs#extract_surface: gone -> replaced by src/markdown/prompt_markers.rs#extract_surface (source.rs only re-exports)
- section_edit.rs#compute_section_end: changed -> reaffirmed (backs off over seg run; plan L94)
- section_edit.rs#extract_surface_markers: gone -> replaced by prompt_markers.rs#is_marker_line + section_edit.rs#find_lost_surface_markers
- anchor/mod.rs#parse_target: changed -> reaffirmed (segment arm for `.md` + `@`, BadForm for bad name; plan Task 4)
- prompts/mod.rs#topic_body: changed -> reaffirmed (routes each guide through `stripped!`; plan Task 3)
- tests/build_rs_reads_its_own_tree.rs#write_probe_crate: changed -> reaffirmed (also writes prompt_markers.rs; plan L92)
Spec:
- build.rs#emit_prompt_surfaces: changed -> reaffirmed (design realised; spec text is the pre-change record)
- build.rs#extract_surface: gone -> src/markdown/prompt_markers.rs#extract_surface
- src/prompts/source.rs#extract_surface: gone -> dropped (re-export, not a symbol), replaced by prompt_markers.rs#is_marker_line
- anchor/mod.rs#parse_target, #impl Source/cut: changed -> reaffirmed (cut has the Segment arm; form takes precedence for `@`)
- prompts/mod.rs#topic_body: changed -> reaffirmed
- added section_edit.rs#find_lost_surface_markers (the gate that replaced `extract_surface_markers`).
The spec's Constraints prose ("holds a copy of extract_surface (build.rs:179)", line numbers) is a dated record of the start state and was not rewritten.

## F. Citations edited (prose only, entry anchors untouched)
- context-map every-mcp-client...: "(lines 1-31)" -> "(its `@seg` marker lines are stripped at build time)"
- context-map the-onboarding-agent...: "(lines 33-80)" -> same wording
- context-map a-session-reads...: "its line 3" -> "its orientation sentence" (the sentence is line 4 now)
- claude-patterns a-description-names...: `source.md:6-10` -> segments `iron-law-full-read` to `iron-law-subagent-brief`
- claude-patterns a-limit-of-the-environment...: `source.md:6` -> `source.md#@iron-law-full-read`
- claude-patterns the-description-says-who...: `source.md:14` -> `source.md#@iron-law-subagent-brief`
- claude-patterns the-final-output...: `:65`/`:75` -> `#@response-embedding-choice` / `#@finish-report` (checked at the pre-segment commit that the lines matched)
- claude-patterns a-guide-caps...: `progressive-disclosure.md:199`, `librarian.md:110` -> their headings (verified against 9329a4351), `iron-laws-detail.md:24` -> `#@iron-law-full-read-anti-pattern`
`codescout box context-engineering/claude-patterns check`: no findings. The other `git grep` hits (prompt-hamsa `source.md:8-10` in `2026-11-25-a-25-il1-s-overlap...`, an eval record of a text as of 2026-11-25) were left: historical measurements, not current-state claims.

## Open for the controller
- `box context-engineering/context-map check` names 2 suspect entries whose anchors changed with Task 3, not with markers: `2026-12-13-a-model-reads-a-guide-and-its-hint-after-the-first-tool-call` (src/prompts/mod.rs#topic_body) and `2026-12-13-every-session-reads-an-opening-guide-in-the-trailing-block` (SUBAGENT_OPENING_BODY, REMINDER_OPENING_BODY, guide_emit.rs#subagent_opener_block). Their prose still looks true, but their `mod.rs:537/:757/:740/:744/:751` line citations are stale too (and `mod.rs:14-15, :43-59, :284, :998, :1038` in the two source.md entries). Not touched; they need a read-and-reaffirm pass.
- Peer-modified files (memories, issues, laws probe, tests/fixtures) untouched.
