---
kind: entry
status: blocked
title: Each non-markdown file that names a source needs a class that only a reader of the line can give
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether inventory proposes a class for code_mentions and apply repoints comments
status_since: 2026-12-17
---

**What happened:** `code_mentions` wants `reader`, `comment` or `fixture` for each non-markdown file. The inventory gives the file, the line and an origin (`code_refs`, `grep`) but not the class. I read 11 trackers' mentions line by line. Most are comments (`///` in `src/`, `#` in `ci.yml`, `rust-toolchain.toml`, `scripts/rb.sh`). A few are readers: `scripts/tc-suites/artifact-entries.json` (expects an entry at the tracker path) and `TEMPLATE_EXEMPT` in `src/librarian/tools/append_entry.rs` (a list of file names). After a migration the comments keep naming a path that no longer exists, and `apply` does not offer to update them.

**Wanted:** the inventory proposes `comment` when the match sits in a comment of the file's own syntax, and `apply` can repoint comments.

## Now

Waits on the operator: whether `inventory` proposes a class for `code_mentions` and `apply` repoints comments. `CodeHit` in `inventory.rs` carries file, line and origin only, and the skill pre-classes only files under `tests/` and `fixtures/` (`references/mapping.md`). Checked 2026-12-17.
