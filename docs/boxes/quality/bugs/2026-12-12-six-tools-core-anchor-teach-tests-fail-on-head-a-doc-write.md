---
kind: entry
status: fixed
title: 'six tools::core anchor-teach tests fail on HEAD: a doc write of an unanchored spec returns {ok, rel_path} with no teach block'
closed: 2026-12-12
created: 2026-12-12
entry_kind: bug
log:
- '2026-12-12 open created codescout:d7cca660-9861-4701-9bfc-0c2b4c86c600'
- '2026-12-12 open -> fixed codescout:d7cca660-9861-4701-9bfc-0c2b4c86c600'
severity: med
status_since: 2026-12-12
---

**What happens:** On `experiments` at `ead974958`/`dc2295ae9` (2026-12-12), `cargo test --lib --no-default-features` ends 12826 passed, 6 failed, all in `src/tools/core/tests.rs`: `a_write_of_an_unanchored_spec_teaches_once`, `each_document_is_taught_once_per_agent`, `a_read_of_an_unanchored_spec_teaches_nothing`, `a_write_outside_the_two_folders_teaches_nothing`, `a_write_of_an_anchored_or_archived_spec_teaches_nothing`, `a_failed_write_and_a_held_write_teach_nothing`. The first panics at the assertion that the answer contains `this document has no anchors, once per agent.`; the answer is `{"ok": true, "rel_path": "docs/superpowers/specs/s.md"}`.

**Verified:** the failure is not mine and not the environment. Run alone it fails; with every `CLAUDE*`, `CODESCOUT*` and `CC_*` variable unset it fails; with `src/util/librarian_guard.rs` restored to HEAD it fails. The only other uncommitted source file in the tree was that one.

**Not established:** the cause. The emitter is `emit_anchor_teach` in `src/engines/emitters.rs`; the test calls `DocWriteTool { mode: 0 }.call_content` directly. Recent commits that touch the area and that I did not bisect: `83e5e114a` (doc and librarian are door-only in every project), `849bac4c4`. Whether the gate passed before them is not checked.

**Resume:** `git bisect` over `cargo test --lib --no-default-features tools::core::tests::each_document_is_taught_once_per_agent` between `849bac4c4` and HEAD.

## Closed

Cause found 2026-12-12: not a regression of HEAD. boxes_root_of (src/tools/core/types.rs) walks up from the project root to a directory that holds docs/boxes or .git. teach_project made a tempdir with neither, so a stray ~/.cache/cc-tmp/docs/boxes (written 2026-12-11 04:19, holds docs/boxes/quality/bugs/ entries) became the anchor root; the spec path then resolved against cc-tmp, is_file failed, and doc_unanchored stayed None. Evidence: the six pass with TMPDIR=/var/tmp/cs-clean-tmp and fail with the default TMPDIR; 083b9ab98 adds an empty .git to the fixture and 152 tools::core tests pass under the polluted TMPDIR. My earlier note that HEAD itself was broken was wrong about the cause: the code is as designed. Not done: the stray cc-tmp/docs tree (134 files, 2 look like real bug entries filed to the wrong directory) is left for the operator; other fixtures that build a tempdir without a .git marker may break the same way.
