---
kind: entry
status: done
title: uncommitted_readme_refusal on stderr prints root-relative git paths that fail from a subfolder
claimed_by: a70afd37
closed: 2026-12-30
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: bare-box-no-writes
status_since: 2026-12-30
---

Found during the Opus review of `739de3f2c` (`bare-box-no-writes`): `src/cli/boxes/commit.rs:757-783` (`uncommitted_readme_refusal`) prints `git add -- <paths> && git commit ... -- <paths>` with root-relative paths to stderr, while `record::commit_line_from` rewrites stdout only. When a first `codescout box add` runs from a subdirectory (`sub/`), running the printed stderr recipe fails with `fatal: pathspec ... did not match any files` (exit 128).

**Next step:** Prefix those lines with `git -C <root>` when the call is not at the repository root, and unify the recipe printed on a first `add`.

## Closed

Fixed and merged in experiments (branch box-add-template-note-and-commit-subdir, commits ab56590c7, 12c9edc87): uncommitted_readme_refusal (commit.rs, flush.rs) and say_not_recorded (record.rs) now prefix `git -C <root>` when called away from the repository root while staying concise at the root; verified end-to-end from `src/deep` in both commit orders with skeleton lines.
