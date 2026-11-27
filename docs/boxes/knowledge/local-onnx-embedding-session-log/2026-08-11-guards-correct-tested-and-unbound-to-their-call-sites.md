---
kind: entry
status: fixed
title: Guards correct, tested, and unbound to their call sites
closed: 2026-08-11
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-1 — Guards correct, tested, and unbound to their call sites

**Observed:** Task 7 review, and again in Task 8's brief as a standing instruction.

**Expected:** `guard_sparse` and `guarded_api_key` were both implemented correctly and both had passing unit tests that died when the guard body was deleted.

**Got:** nothing bound either to `from_env`. Replacing `guarded_api_key(url, key)` with the raw `config.api_key.clone()` survived the entire 3505-test suite — and that mutation *is* a project.toml key sent in cleartext to `http://embed.example.com`. Deleting `guard_sparse(&config, lite)?` also survived, which is the silent dense degradation the guard exists to prevent.

**Probable cause:** unit-testing a guard proves the guard works; it says nothing about whether the code path invokes it. The two questions look identical and are not.

**Fix:** extract the wiring into a callable seam (`build_embedder`) so the guards sit inside something a test can invoke, then mutate the *call*, not the function.

**Severity:** high — one of the two mutations is a credential leak.

**Status:** fixed-verified — both call-site mutations now kill named tests.

**Index row:** | F-1 | 2026-08-11 | high | test-design | fixed-verified | Guards correct, tested, and unbound to their call sites — deleting the call survived the whole suite |
