---
kind: entry
status: open
title: A malformed key-space.toml in the working tree refuses every doc create of an entry or collection, while the commit gate reads the index
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/issues/2026-11-21-singleton-repo-template-collides-with-its-own-key.md
status_since: 2026-11-21
---

**Open. Taken by session b6cd198c (codescout-fe): uncommitted tests in `src/librarian/tools/create_lifecycle_tests.rs` (2026-11-22) already pin the empty-key-space fallback; do not duplicate.** The door's key check (`check_key`, `src/librarian/tools/create_lifecycle.rs`) reads `.codescout/key-space.toml` from the working tree since `efa0b9e0b`. The commit key gate reads it from the index (`src/cli/key_gate.rs`). A peer session's half-edited, uncommitted `key-space.toml` in a shared checkout now makes every `doc create` of an entry or a collection fail, by name, until the file parses. The gate does not see that edit, and it exits 2 on a malformed file.

**Came from.** The final review of box templates (Opus, finding 3, confidence medium). The controller kept the hard refusal as a ruling, because a fallback changes the door contract a third time.

**What would close it.** Either of: on a load error use an empty key space (it counts more holders, so the door is only stricter than the gate and never accepts a key the gate refuses), and name the parse error only when a holder is found; or a decision here that the hard refusal stays.
