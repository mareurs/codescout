---
kind: entry
status: done
title: The door key check honours key-space.toml, so a repository singleton template can make its box
anchors:
- '.codescout/key-space.toml sha256:ee8c1f34d0d29426c698e3f91e9699f04b3942547c5091dc187968caf66fe642'
closed: 2026-11-21
created: 2026-11-21
direction: box
entry_kind: decision
log:
- '2026-11-21 done created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 done confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-26 done confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-12-13 done confirmed codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
source: docs/issues/archive/2026-11-21-singleton-repo-template-collides-with-its-own-key.md
status_since: 2026-12-13
---

**Decision.** `check_key` in `src/librarian/tools/create_lifecycle.rs` skips a checkout path for which `KeySpace::is_outside` is true, reading `.codescout/key-space.toml` the way the commit key gate and the derived index do. A repository that uses templates lists its template folder (`.codescout/box/templates` here) under `exclude` (this repository does). Fix commit `efa0b9e0b`, patch-id `bdc2563c83f4`.

**Reason.** A repository template file `.codescout/templates/<name>.md` is a checkout `.md` file, so its stem is a key. A singleton template takes its own name as the key of its box, so the door refused the key for ever. The librarian indexes those files as documents unless the repository excludes them, so a skip in `check_key` alone would have let the door accept a key that the derived index flags as a collision and the gate refuses. The door now reads the same rule.

**Rejected.** A default exclusion of `.codescout/templates` inside `KeySpace` (a wide blast radius: the derived scan, the gate, `cite_text` and the worktree layer all read it). A singleton key other than the template name (breaks "one per repository, key is the name"). Singletons only as built-in templates (no built-in singleton exists, and it would cripple the most natural repository template).

**Reverse it if.** A session that creates documents by `doc create` expected the door to block keys held by files under an excluded subtree. The effect is only more acceptances, the same ones the gate already accepts, plus one new refusal: a malformed `key-space.toml` (see the open entry on it).

## Reaffirmed

2026-12-13: checked at the bytes. The decision holds. `check_key` (`src/librarian/tools/create_lifecycle.rs:217`) still keeps a holder only when `!space.is_outside(p)` (`:256`), and `.codescout/key-space.toml` still excludes `.codescout/box/templates` (line 52). The one commit since 2026-11-26 that touched the file, ea1254537, added one excluded subtree, `src/librarian/lifecycle/types`, and left that line as it was.
