# Task 5 report: segment source.md and the bootstrap and iron-laws guides

Commits: `2c752fbe1` (prompt files + src/prompts/mod.rs), `d39cdfca2` (re-anchor).

## Segment names

source.md `server_instructions` (14 + 9 segments): server-intro, iron-law-full-read (heading + law 1),
iron-law-structural-edit, iron-law-run-command, iron-law-markdown-read, iron-law-markdown-edit,
iron-law-subagent-brief, quickref-know-name (heading + first row), quickref-unsure-search-by-description,
quickref-exact-string, quickref-who-calls, quickref-structural-edit, quickref-text-edit,
quickref-activate-home, deeper-guidance-box (heading + line), deeper-guidance-scribe.

source.md `onboarding_prompt`: onboarding-role, memories-write-instruction, memory-development-commands,
memory-gotchas, memories-merge-existing, memories-done-condition, ask-user-questions, ask-user-fold-answers,
response-repo-name, response-embedding-choice, response-gitignore-commit, response-gitignore-note,
finish-no-yes-stop, finish-commit-with-yes, finish-run-box, finish-linked-worktree, finish-report,
gathered-project-data.

project-activation-bootstrap.md: bootstrap-load-project-knowledge, bootstrap-read-memory-topics,
bootstrap-box-tracking, bootstrap-long-task-wake, bootstrap-reconnaissance, bootstrap-verify-at-the-bytes.
-subagent.md: bootstrap-subagent-orientation, bootstrap-subagent-verify. -reminder.md: bootstrap-reminder.

iron-laws-detail.md (37): iron-laws-detail-intro, iron-law-full-read-{rule,line-range,anti-pattern,why},
iron-law-structural-edit-{rule,gate,rename},
iron-law-run-command-{rule,terminal-filter,early-exit-filter,timeout,pipe-gate,gate-messages,bounded-lhs,
right-side-trims,two-gates,windows-find,read-mode,grep-exempt,metadata-allowed},
run-command-{unfiltered-output,unfiltered-output-lines,unfiltered-truncated,producer-exit-code} (the four
bullets of the terminal-filter list), iron-law-markdown-read-{rule,refused},
iron-law-markdown-edit-{rule,gate,plain-text,ledger,batch,frontmatter},
iron-law-subagent-brief-{rule,guide-ledger,checklist}, iron-laws-detail-related.

## marker-only-diff

`python3 scripts/marker-only-diff.py <the five files>` printed nothing and exited 0 (before the commit).
`git diff --stat`: 80 insertions, 0 deletions across the five prompt files.

## Deviation: SEGMENTED is now a function

`const SEGMENTED: &[(&str, &str)]` cannot hold a `source.md` surface slice: `extract_surface` is not
`const`, and `segments()` refuses a whole source.md (it holds `@surface`/`@end` lines). I replaced the const
with `fn segmented() -> Vec<(&'static str, &'static str)>` in the `src/prompts/mod.rs` tests
(`every_segmented_text_is_covered` loops over it). Labels: `src/prompts/source.md#server_instructions`,
`src/prompts/source.md#onboarding_prompt`, and the repo-relative guide paths. Tasks 6 and 7 append entries
to the `vec![...]` there, and `segmented_covers_the_whole_scope` should read `segmented()`.

## Tests

`scripts/with-slot.sh cargo nextest run --lib prompts::` 194/194 pass (incl. `every_segmented_text_is_covered`,
`no_shipped_guide_text_holds_a_seg_marker`, both `prompt_surfaces_*_snapshot`, both `extracts_*_byte_for_byte`);
`--test packaged_includes` 12/12 pass. rustfmt check clean (the commit hook ran it too).

## Re-anchoring (commit d39cdfca2)

Re-anchored, marker file the only changed anchor, reason "re-hashed: @seg markers added, text unchanged":
- context-engineering/context-map `2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or` (three bootstrap guides)
- context-engineering/context-map `2026-12-13-every-mcp-client-reads-server-instructions-in-the-system` (source.md)
- context-engineering/context-map `2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response` (source.md)
- docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md (`codescout anchors --reaffirm`; one anchor changed)

Left:
- quality/bugs `2026-12-01-the-onboarding-prompt-asks-the-user-five-times-and` and `...states-facts-the-code-contradicts`: status fixed (terminal).
- runtime/residuals `2026-11-18-buddy-gates-md-law-6-is-not-synced-to-source-md`: status done (terminal).
- `.codescout/memories/architecture.anchors.toml` and `conventions.anchors.toml` anchor `src/prompts/source.md`
  with a hash that already differed from the pre-commit file; `architecture.anchors.toml` is also modified by a
  peer. Not touched. They need a `memory reviewed` by whoever owns them.
- docs/superpowers/specs/2026-12-13-prompt-engineering-graph-design.md: matched my grep only by prose; it has
  no anchor at my files (its drifted anchor is `parse_target`, not mine).

## Concerns

- The two context-map entries' prose still cites `src/prompts/source.md (lines 1-31)` and `(lines 33-80)`;
  the markers moved those line numbers. Text is unchanged, so I did not edit them.
- `codescout box <box> reaffirm` takes the reason as `--text reason -` on stdin, not the brief's
  `--text "..." -` form; the wording is the same.
