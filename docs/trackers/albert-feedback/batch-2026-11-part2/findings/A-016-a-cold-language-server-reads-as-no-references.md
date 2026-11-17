# A-016 — a language server that is still loading reads as "No references found at position" and "0 edges"

- **Kind:** friction
- **Severity:** med
- **Surface:** `edit_code` (rename), `references`, `call_graph`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:**

1. Rust fixture `tests/fixtures/edit-eval-rust` (a separate crate inside the repository), `edit_code(action="rename", symbol="target_fn", path="…/rename_target.rs", new_name="renamed_fn")`, once from the parent project and once with `workspace=<fixture root>`.
2. The same pinned call again a few minutes later.
3. Right after `workspace(activate)` on the repository itself: `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")` and `call_graph(symbol="RecoverableError/with_hint", path="src/tools/core/types.rs", direction="callers", max_depth=1)`.

**Expected:** a language server that has not finished loading is reported as such ("still starting, retry in N seconds"), or the call waits inside its budget.

**Got:**

```
1 (twice): LSP error (code -32602): No references found at position
2:         ok, files_changed 3, total_edits 4     (the identical call)
3 references: "LSP request timed out after 30s: textDocument/references" (hint: retry in a moment);
              the retry returned 373 references
3 call_graph: warning "could not analyze 1 hop(s) … timed out after 30s", then
              "callers: 0 edges across 0 files"
```

In case 1 the message says the symbol has no references, which is false. In the `call_graph` case the headline is `0 edges`, and the warning is above it.

**Repro:** 1 (2/2), 2 (1/1), 3 (2/2), measured 2026-11-17. `workspace(status)` shows no per-language readiness field.

**Measured:** 2026-11-17: the calls above; case 2 succeeded with no change in between.

**Root cause:** not investigated. Case 1 maps an LSP error to a message that reads as a result.

**Evidence:** quoted above.

**Cost:** 30 s per timeout, and for case 1 a misleading "no references" that could send an agent to a manual find/replace.

**Known?** Same family: `docs/trackers/frictions/symbols-zero-matches-hides-a-failed-language-server.md` (other tool). The cold-start latency itself is in the repo's `lsp-cold-start-latency` memory.

**Idea:** a readiness field per language in `workspace(status)`; map "no references found" from a not-yet-ready server to a `RecoverableError` with a retry hint; lead `call_graph` with `incomplete` when a hop timed out.
