---
kind: entry
status: fixed
title: box mv deletes the source box readme even when it contains authored content
closed: 2026-12-10
created: 2026-12-10
entry_kind: bug
log:
- '2026-12-10 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-10
anchors:
- src/cli/boxes/mv.rs#is_generated_box_readme sha256:0927a23ed26ff4029f9eb2e43c86ced7269d008daf7cbaa4ba5d915de7405fd0
---

## Reproduction

In a temporary Git repository, moving the only collection out of a box caused `box mv --apply` to remove its `readme.md`. The dry-run and applied JSON reported it in `box_removed` even when it held a prose paragraph or a frontmatter summary.

## Fix and verification

Automatic cleanup is limited to readmes that match a generated stub byte for byte. The dry run and apply name the retained README as `kept` in text and `box_kept` in JSON. The regression checks prose, summary and a custom title, along with the actual move and the commit pathspec.

The rebuilt CLI preserved both authored examples byte for byte and still opened the old box's readme. It removed a plain stub and the default stub of a hyphenated box created by `box new`. `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `70dc0bc50aa3722143ccfe3bfa5cfd37e70d8273`
- **patch-id:** `a9e4a7aa80a45a554426420b4b177aab1166c02d`
