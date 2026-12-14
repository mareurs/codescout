---
kind: entry
status: in-force
title: 'Hint channel slices 1-2: Open (the user decides)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 edited:title codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Consent-gated relocation (decision A): DECIDED 2026-11-05 by the operator, option 1: keep relocating with or without the CLAUDE.md consent statement (the design's "degrades to advisory" case). The effect without the statement stays unmeasured: slice 4 must include an arm WITHOUT the declaration. The operator then chose to ACTIVATE the declaration in the codescout checkout now, unmeasured: `/home/marius/work/claude/codescout/CLAUDE.local.md` (untracked, excluded via `.git/info/exclude`, withdraw by deleting it) holds the eval's sentence with the tag `[cs-verified]`; it applies to every session started in that checkout (peers too) and takes effect only in sessions started after 2026-11-05 evening. `CLAUDE.md` was at 5598 of 5600 bytes when this was decided and is ~5895 of 5900 now (`CLAUDE_MD_BYTE_BUDGET`, `src/prompts/mod.rs`; test `claude_md_stays_within_its_byte_budget`), so it still cannot hold it. Publishing the text in the companion README: not done. Measure afterwards (slice 4).
- Token rotation: `/home/marius/.config/s5/token` (default account, used for Task 4) and `token-claude-stef` (used for Task 1) are both recorded exposed in `research/setup-ab-eval-token-files`.
- The merge is DONE (operator decision A by default: the hook relocates with or without the CLAUDE.md consent statement; decide gating with slice 3). Still open: the release (`./scripts/release.sh codescout-companion`, clean main, cold restart of every Claude Code instance, refresh tracker `cc8cb9e23ab5cc67`, remove "(not released)" from the companion README).
- Later slices: 3 consent text, 4 product-path measurement (pre-register before data), 5 more hint classes; buddy hook bugs `claude-plugins:docs/issues/2026-11-04-buddy-native-bash-hint-names-find-symbol-which-no-longer-exists.md`, `claude-plugins:docs/issues/2026-11-04-buddy-forgot-restore-check-keys-on-retired-activate-project.md` (moved from codescout 2026-11-09; both FIXED 2026-11-09 in claude-plugins `03eaaa5` and `aa97199`, see `bug-triage-2026-11-09`); compaction persistence of relocated context unmeasured.

**Part of:** [[harness-delivered-hints-slices-1-and-2-state-and-resume]]
