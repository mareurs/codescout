---
kind: entry
status: open
title: The symbols overview of a git-ignored directory offers a glob scan that matches no file
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: 16db92b40
status_since: 2026-12-30
---

`symbols(path="target")` counts files inside the git-ignored directory and offers `symbols(path="target/**/*")` to scan the full tree, but `resolve_glob_for` (`src/fs/mod.rs`) starts at the project root and prunes git-ignored and unregistered hidden directories, returning zero matches.

**Next step:** Decide whether `resolve_glob_for` should root its walk at the literal directory prefix of the glob (matching `list_overview`) or whether `full_tree` in `src/tools/symbol/list_overview.rs` should suppress the glob hint on ignored/hidden directories.
