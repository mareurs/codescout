# Task 7 report: segment progressive-disclosure, symbol-navigation, workspace-state, workspace_onboarding_prompt

Commits: 6a9bf7afb (segments + src/prompts/mod.rs `segmented()`), 78a0ee506 (re-anchor).

## Segments per file (count, fenced blocks)

All names unique per file, match the name regex, line 1 of each file is a `@seg`. No `@seg` inside a fence (checked by a fence-state scan).

- guides/progressive-disclosure.md: 30 segments, 2 fenced blocks (both closed, none holds a marker). Families: `disclosure-`, `buffer-` (budget, read, json-path, hint, internals, stderr), `bg-` (job, wait, no-wake), `path-relative-`, `anti-pattern-`.
  disclosure-handle-overview, buffer-budget-inline-limit, buffer-read-envelope-fields, buffer-query-example, buffer-json-path-star, buffer-json-path-grammar, buffer-hint-and-placeholder, buffer-internals-reading-makes-no-buffer, buffer-internals-cmd-handle-kept, buffer-stderr-err-suffix, buffer-stderr-bare-search-misses, buffer-stderr-line-numbers-per-stream, buffer-stderr-err-on-bg-file-tool, bg-job-start-and-end-turn, bg-job-step-start, bg-job-step-end-turn, bg-job-step-read-after-wake, bg-wait-is-a-job, bg-wait-at-a-time, bg-wait-on-a-condition, bg-no-wake-arrives, bg-no-wake-server-ended, bg-no-wake-foreign-process, path-relative-banner, path-relative-allowlist, path-relative-run-command-verbatim, path-relative-workspace-notice, anti-pattern-handle-to-foreign-reader, anti-pattern-pipe-into-trimmer, anti-pattern-result-round-trip.
  The `<!-- serves: ... -->` comment stays directly under its heading; the `@seg` sits above the heading.
- guides/symbol-navigation.md: 9 segments, 0 fenced blocks. The per-language table is one segment with its heading and lead-in (`language-quick-reference-table`); the closing note on `kind` is `language-kind-function-and-type`.
  symbol-nav-overview, generic-hierarchical-nav, generic-find-then-read-body, generic-kind-filter, generic-impact-analysis, language-quick-reference-table, language-kind-function-and-type, related-buffer-handle, related-iron-law-read-source.
- guides/workspace-state.md: 17 segments, 0 fenced blocks. Families `activate-`, `home-foreign-`, `subagent-`.
  server-holds-one-active-project, activate-switches-project, activate-prewarms-lsp, activate-answers-in-text, activate-relative-paths-note, activate-guide-hints, home-foreign-first-project-read-write, home-foreign-reactivate-home, path-relative-root-fields, subagent-activate-moves-only-itself, subagent-root-survives-restart, subagent-cannot-focus-workspace-member, subagent-without-activate-follows-main, subagent-codex-pin-every-call, subagent-guide-ledger, pinning-per-call-workspace, unpinned-concurrent-use-unsupported.
- workspace_onboarding_prompt.md: 31 segments, 7 fenced blocks (all closed, none holds a marker). Family `phase-N-*`. The phase-3 subagent prompt template (lead-in plus its fence) is one segment; the `{{include: memory-templates.md}}` line is its own segment.
  workspace-mode-intro, memory-templates-include, phase-1-survey-steps, phase-1-exploration-summary, phase-1-hard-gate, phase-2-orphan-detection, phase-2-orphan-prompt, phase-2-orphan-answer-yes, phase-2-orphan-answer-no, phase-2-hard-gate, phase-3-dispatch-parallel, phase-3-subagent-prompt-template, phase-3-hard-gate, phase-4-read-back-each-topic, phase-4-matrix-cell-states, phase-4-retry-loop, phase-4-abort-message, phase-4-hard-gate, phase-5-read-project-memories, phase-5-write-workspace-memories, phase-5-write-system-prompt, phase-5-verify-after-writing, phase-5-hard-gate, phase-6-compute-memory-table, phase-6-locate-memories-section, phase-6-confirm-prompt, phase-6-answer-yes, phase-6-answer-no, phase-6-hard-gate, final-summary-block, final-summary-skipped-marker.

## marker-only-diff

`python3 scripts/marker-only-diff.py <the four files>` exits 0 and prints nothing. `git diff --stat` before the commit: 87 insertions, 0 deletions across the four files (30+9+17+31).

## How the workspace onboarding prompt is read and stripped

`src/prompts/mod.rs` `load_prompt("workspace_onboarding_prompt.md")` reads it as `stripped!(include_str!("workspace_onboarding_prompt.md")).replace(INCLUDE_MARKER, MEMORY_TEMPLATES)` (mod.rs ~line 1038). `stripped!` removes the `@seg` lines at run time and the include marker is then substituted. The three guides go through `topic_body` as `stripped!(include_str!("guides/<name>.md"))` (mod.rs 790-793).

Other places that touch the prompt:
- `src/tools/onboarding.rs:2251` and the tests in `src/prompts/mod.rs` call `load_prompt`, so they see stripped text.
- `mod.rs` test `no_advertising_text_names_a_non_public_guide` reads the file raw with `read_to_string`. It only scans for `get_guide("...")`, which a marker line cannot carry, so markers do not affect it. Nothing needed fixing.
- `src/librarian/tools/audit_doc_refs/mod.rs:435` only lists the path in an exclude glob.

Result: no test broke and no read needed a fix. The shipped prompt text is unchanged.

## Tests

- `scripts/with-slot.sh cargo nextest run --lib prompts::` passes 194/194, including `every_segmented_text_is_covered` and `no_shipped_guide_text_holds_a_seg_marker` with the four new files in `segmented()`.
- `--test packaged_includes` passes 12/12.
- The full gate was not run.

## Re-anchor (commit 78a0ee506)

Anchored documents found: 3.
- Re-anchored: `docs/boxes/context-engineering/context-map/2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a.md`.
  - `codescout box context-engineering/context-map check` listed it as suspect with progressive-disclosure, workspace-state and symbol-navigation changed. Those are its only three anchors, all of them marker files of this task.
  - I ran `reaffirm ... --text reason -` with "re-hashed: @seg markers added, text unchanged".
  - The tool also moved the `anchors:` block up in the frontmatter, so the diff shows it as moved.
- Skipped, terminal: `docs/boxes/quality/bugs/2026-12-01-the-workspace-onboarding-prompt-names-the-removed-force.md` (status `fixed`, closed 2026-12-03). `box quality/bugs check` reports no findings for it.
- Left, other anchors drifted: `docs/superpowers/specs/2026-11-09-progressive-disclosure-split-by-tool-design.md`. `codescout anchors` shows `progressive-disclosure.md changed` and also `src/prompts/mod.rs#SECTION_WAIVERS changed`. I did not re-hash it. A human must look at the SECTION_WAIVERS drift first.
- Other mentions of the four files are body prose or archived issues with no frontmatter anchor. `docs/conventions/workspace-state-derivations.md` names workspace-state.md only in prose.

Not touched, as instructed: the anchors of this project's own spec and plan (docs/superpowers/specs|plans/2026-12-13-prompt-surface-segments*), and the peer-modified working-tree files.

## Concerns

None blocking. One note: the spec 2026-11-09-progressive-disclosure-split-by-tool-design.md stays stale until its SECTION_WAIVERS anchor is reviewed.
