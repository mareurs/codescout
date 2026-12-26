---
kind: entry
status: fixed
title: box flush commits the entries of a batched ledger whose readme is untracked, so HEAD holds entries without their collection
closed: 2026-12-26
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
- '2026-12-26 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-26
---

**Summary:** in a collection with `commit: batched` whose `readme.md` is not in git, `codescout box flush` commits the entry and not the readme. History then holds entries of a collection that nothing defines, the state that [[2026-11-27-commit-new-entries-commits-an-entry-while-its-collection]] (fix `5ae388cfc`) removed for `new-entries`.

**Measured (2026-12-26, binary of `feat/promote-ruling` at `cc8649b69`, throwaway repository, caller with a session id):** a friction promoted by the root view, then `box flush`: the commit held the entry only; HEAD had no `readme.md` of that collection.

**Fix (proposal):** `flush` uses the same check (`uncommitted_readmes`, `src/cli/boxes/commit.rs`) and refuses with the same line.

**Test to add:** batched ledger with an untracked readme, one new entry, `flush`: refused and the readme named.

## Now

Fixed in `3abf4a3f9`, `a20ccf9f3`, and `98ad6cb0d` (merged into `experiments` at `91f3290ad`).

- `flush::verdict_of` (shared with `pending::read` and `pending::sweep_at`) now checks `commit::uncommitted_readmes` for new entries (`head == Blob::Absent`), marking them `Verdict::Stuck` with all missing readmes (box + collection) in one refusal command while leaving their batch records intact and allowing sibling collections with committed readmes to flush cleanly.
- `commit::holds_readme` and `disk_readme` recognize case-insensitive `README.md` (with `--full-tree` on `git ls-tree` for subdirectory roots), and `flush` walks ancestors below the box to resolve plain subfolders and `scripts/readme.md` to their enclosing collection.
- Verified: `226/226` targeted lib tests (`cli::boxes::flush`, `commit`, `pending`, `open`), `18/18` `cli_box -- flush`, `cargo clippy --lib --bins` and `--no-default-features --lib --bins` (0 warnings), `rustfmt --check` clean.

## Fix provenance

- **SHA:** `3abf4a3f9057cd4759ec3a07966400fff1f4c301` (`experiments`)
- **patch-id:** `1bc594ac7af941dce9f89f28345dce35497e9bd6`
- **SHA:** `a20ccf9f3548040508a4ac7765dead631936e4cf` (`experiments`)
- **patch-id:** `28c6d630aef3fc6f135d25bd44bb838b8bcb3c08`
- **SHA:** `98ad6cb0d6d37723dd2166fbe11c850eac6eac2a` (`experiments`)
- **patch-id:** `a33c8be530d6de5e6ba036fcc525694949806422`
