# Task 6 report: segment the librarian, librarian-runtime, tracker-conventions, scribe and scripting guides

Commits: 56bbffd37 (segments + `fn segmented()` entries), 016ca8811 (re-anchor).

## Segments (all in `src/prompts/guides/`)

librarian.md (40): librarian-guide-intro, artifact-model, artifact-model-name-by-key, artifact-model-create-find-first, artifact-model-rel-path-move, trackers-backing-store, filter-syntax-ast, filter-syntax-kind-status-params, filter-syntax-tags-owners-scalars, filter-syntax-rel-path, filter-syntax-times, filter-syntax-scope, filter-syntax-semantic-fallback, filter-syntax-entry-grain, tracker-workflow-intro, tracker-repeating-rows-in-box, tracker-table-needs-entry-headings, augmentation-lifecycle, tracker-change-one-entry-in-box, tracker-rekey-prefix, body-editing-surfaces, body-edit-anti-pattern-section-writeback, body-edit-no-replace-parent, body-edit-shrink-guard, librarian-actions-opt-in-refusals, librarian-actions-table, doctor-report-scope, event-log-intents, event-log-text-twin-documents, event-log-body-forensics, graph-relationship-map, graph-link-writes-relations-line, opted-in-checkout-resolution, opted-in-checkout-box-writes-from-worktree, archiving-moving-trackers, move-stage-both-halves, move-consequence-stage-rewritten-files, move-consequence-key-changed, delete-needs-opted-in-checkout, common-mistakes-table.

librarian-runtime.md (18): runtime-guide-intro, scope-defaults-response-block, scope-umbrella-widen-hints, scope-semantic-find-coverage, writes-round-trip, state-source-of-truth-table, state-augment-writes-nothing, state-reindex-leaves-augmentation, state-move-relocates-file, vector-cache-location-and-key, vector-cache-fill-and-miss, vector-cache-embedded-count-and-failure, vector-cache-growth-and-removal, classifier-overrides, classifier-rule-fields-table, classifier-tags-flag-family, classifier-find-family-by-tag, cross-session-tracker-behavior.

tracker-conventions.md (7): box-definition, non-box-file-uses-doc-tool, citing-key-forms, citing-key-is-file-stem, entry-lines-valid, entry-lines-rests-on, entry-lines-read-at-line-start.

scribe.md (14): scribe-purpose, scribe-launch-call, scribe-launch-fork-has-conversation, scribe-launch-background, scribe-launch-no-box-writes-while-running, scribe-launch-no-fork-fallback, scribe-contract-use-box-verbs, scribe-contract-run-git-line, scribe-contract-commit-explicit-paths, scribe-contract-batched-box-flush, scribe-contract-write-in-current-checkout, scribe-contract-touch-no-code, scribe-contract-file-only-the-brief, scribe-reply.

scripting.md (13): scripting-when-to-script, scripting-run-stdin, scripting-run-file, scripting-run-install-package, scripting-one-off-example (lead-in plus the fenced example), scripting-return-shapes, scripting-find-iter-pages-all, scripting-errors-and-workspace, scripting-doc-body-raw-string, scripting-exit-codes, scripting-help, scripting-first-run-manifest, scripting-full-rights.

Judgment calls: the librarian-actions table, the common-mistakes table and the runtime state and classifier-field tables are each one segment (a marker between rows would break the table). `event-log-text-twin-documents` is one 20-line paragraph kept whole (one dense rule list in a single paragraph; cutting it would split mid-sentence). No marker sits inside a fence.

## Verification

- `python3 scripts/marker-only-diff.py <the five files>`: no output, exit 0 (run on the working tree before commit; 92 inserted marker lines, `git diff --stat` shows insertions only).
- `scripts/with-slot.sh cargo nextest run --lib prompts::`: 194 passed, 0 failed (includes `every_segmented_text_is_covered` and `no_shipped_guide_text_holds_a_seg_marker` with the five new files).
- `scripts/with-slot.sh cargo nextest run --test packaged_includes`: 12 passed.

## Re-anchor

Anchored documents found (frontmatter anchors on the five files): 
- `docs/boxes/context-engineering/context-map/2026-12-13-a-model-reads-the-librarian-and-box-guides-after-a-doc-call.md` (anchors librarian.md, tracker-conventions.md, scribe.md): checked at HEAD in a throwaway worktree first (not suspect), after my commit the only drifted anchors were my three marker files; reaffirmed with `codescout box context-engineering/context-map reaffirm <entry> --text reason -`; committed in 016ca8811; the check no longer lists it.
- `docs/superpowers/specs/2026-11-23-one-tracker-model-design.md` (anchors tracker-conventions.md): LEFT. At HEAD (before my commit) its other anchors were already stale (`src/librarian/tools/append_entry.rs#call`, `src/prompts/mod.rs#SECTION_WAIVERS` "differs from the anchored hash"), so the rule forbids re-hashing it. It needs a human decision on those two.
- Other suspect entries in context-map (`...a-guide-and-its-hint-after-the-first-tool-call` on `mod.rs#topic_body`; `...every-session-reads-an-opening-guide-in-the-trailing-block` on `mod.rs#SUBAGENT_OPENING_BODY`, `#REMINDER_OPENING_BODY`, `guide_emit.rs#subagent_opener_block`) were already suspect at HEAD and are not mine: untouched.
- Prose mentions of the guide paths in trackers, prompt-hamsa entries and archives carry no anchors: no action.
