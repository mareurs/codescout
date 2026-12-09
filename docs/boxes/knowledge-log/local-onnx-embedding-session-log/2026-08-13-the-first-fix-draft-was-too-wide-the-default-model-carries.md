---
kind: entry
status: fixed
title: 'The first fix draft was too wide: the DEFAULT model carries the rejected prefix'
closed: 2026-08-13
created: 2026-08-13
entry_kind: finding
status_since: 2026-08-13
archived: 2026-11-28
---

## F-8 — The first fix draft was too wide: the DEFAULT model carries the rejected prefix

**Observed:** 2026-08-13, full-suite run after implementing the url/local-dir conflict guard.

**When:** The guard was written to reject a url alongside any `local:` **or** `local-dir:`
model — which reads as obviously correct, since both name in-process ONNX.

**Expected:** a guard on a contradictory configuration touches only contradictory configurations.

**Got:** `agent::tests::memory_embedder_is_built_from_the_shared_code_embedder` failed.
`default_embed_model()` **is** `"local:AllMiniLML6V2Q"` (`src/config/project.rs:384-386`),
so "url configured, model left unset" — an ordinary remote deployment — arrives carrying a
`local:` prefix the operator never chose. The guard would have rejected every such setup.

**Probable cause:** reasoning about the model string as though it always reflects operator
intent. It does not: it is the result of a three-way merge whose last fallback is a constant
that happens to name a local backend.

**Workaround / fix:** narrowed to `local-dir:`, which has no default and is therefore
unambiguously intent. The residual — a url still silently beating an explicitly-chosen
`local:` — is recorded in the bug file's Resume rather than hidden, and
`build_embedder_accepts_a_url_with_the_defaulted_local_model` asserts its own premise so
that changing the default forces a re-derivation.

**Severity:** med — caught by an existing test before it could ship, which is the system
working. Worth logging because the wrong version was the *intuitive* one, and because the
test that caught it did so only incidentally (it builds from a root-less config).

**Status:** fixed-verified — `38e0980b`.

**Index row:** | F-8 | 2026-08-13 | med | fix-design | fixed-verified | The first fix draft was too wide: the DEFAULT model carries the prefix the guard rejected |
