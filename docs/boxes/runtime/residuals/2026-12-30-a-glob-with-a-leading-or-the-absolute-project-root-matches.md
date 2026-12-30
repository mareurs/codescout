---
kind: entry
status: done
title: A glob with a leading ./ or the absolute project root matches no file in resolve_glob_for
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `symbols-glob-and-overview-async-walks` (`6b2e025e8`): `symbols(path="./src/*.rs")` or a glob prefixed with the absolute project root matches nothing in a readable tree because `globset` compares against `entry.path().strip_prefix(&root)`.

**Next step:** Strip a leading `./` (and the project root prefix) before building the glob in `src/fs/mod.rs`.

## Closed

Fixed in b3c3e787a and 706f355ba (merged into experiments): resolve_glob_for normalizes leading ./, project-root prefixes, doubled //, /./, and trailing / before compiling the glob, refuses absolute globs outside the project root before walking, and full_tree_call emits ./ for an empty root path (807/807 tests on both feature sets, 6/6 mutants killed).
