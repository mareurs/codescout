---
kind: entry
status: fixed
title: Tests green only because of this machine's ambient environment
closed: 2026-08-11
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-6 — Tests green only because of this machine's ambient environment

**Observed:** Task 6 round 3, and again in Task 9's own first draft.

**Got:** `from_env_and_project_none_root_has_no_embeddings_section` passed only because this host exports `CODESCOUT_EMBEDDER_MODEL_NAME` and `CODESCOUT_EMBED_MODEL` but *not* `CODESCOUT_EMBEDDER_MODEL`. On a host exporting the latter it fails. Separately, Task 9's status test initially checked only `CODESCOUT_EMBEDDER_URL` and missed the `CODESCOUT_EMBED_URL` sibling family — the same two-families footgun the task exists to document.

**Probable cause:** a test that reads process env has as many hidden inputs as the developer's shell has variables.

**Fix:** express against the pure seam with an explicit `EmbedEnv::default()`. Verified immune by exporting the variables that would have broken it.

**Severity:** med — never wrong in CI, wrong on some contributors' machines.

**Status:** fixed-verified.

**Index row:** | F-6 | 2026-08-11 | med | test-design | fixed-verified | Tests green only because of this machine's ambient environment |
