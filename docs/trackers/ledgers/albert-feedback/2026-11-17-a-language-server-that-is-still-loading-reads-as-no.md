---
kind: entry
status: known
title: A language server that is still loading reads as "No references found" and "0 edges"
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 known created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: edit_code rename, references, call_graph
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-016, reported 2026-11-17. Albert filed it as `known` (a family of existing findings); the specific calls are not filed.

**Did:**

1. Rust fixture `tests/fixtures/edit-eval-rust` (a separate crate inside the repository): `edit_code(action="rename", symbol="target_fn", path="…/rename_target.rs", new_name="renamed_fn")`, once from the parent project and once with `workspace=<fixture root>`.
2. The same pinned call again a few minutes later.
3. Right after `workspace(activate)` on the repository itself: `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")` and `call_graph(symbol="RecoverableError/with_hint", path="src/tools/core/types.rs", direction="callers", max_depth=1)`.

**Expected:** A language server that has not finished loading is reported as such ("still starting, retry in N seconds"), or the call waits inside its budget.

**Got:**

```
1 (twice): LSP error (code -32602): No references found at position
2:         ok, files_changed 3, total_edits 4     (the identical call)
3 references: "LSP request timed out after 30s: textDocument/references" (hint: retry in a moment);
              the retry returned 373 references
3 call_graph: warning "could not analyze 1 hop(s) … timed out after 30s", then
              "callers: 0 edges across 0 files"
```

In case 1 the message says the symbol has no references, which is false. In the `call_graph` case the headline is `0 edges` and the warning is above it. `workspace(status)` shows no per-language readiness field.

**Repro:** Case 1 2/2, case 2 1/1, case 3 2/2. Case 2 succeeded with no change in between.

**Root cause:** Not investigated. Case 1 maps an LSP error to a message that reads as a result.

**Re-check 2026-11-17 (server build `325a43f86`): partly.** A cold Python language server during an `edit_code rename` gave `status: incomplete` with a `completeness_warning` ("the LSP resolved no reference outside the declaration file … the language server under-reported"), not the false "No references found at position" error of case 1. `references` and `call_graph` timeouts were not re-run.

**Cost:** 30 s per timeout. For case 1, a misleading "no references" that could send an agent to a manual find and replace.

**Known?** Same family: `docs/trackers/frictions/symbols-zero-matches-hides-a-failed-language-server.md` (other tool), `docs/trackers/frictions/references-zero-warning-blames-a-warming-index.md`, `docs/issues/archive/2026-08-27-references-symbol-not-found-while-lsp-warms.md`, and the class `docs/trackers/issue-clusters/IC-7-lazy-warmup-bills-the-first-caller.md`. The cold-start latency is in the memory `research/lsp-cold-start-latency-20261110`.

**Idea:** A readiness field per language in `workspace(status)`. Map "no references found" from a not-yet-ready server to a `RecoverableError` with a retry hint. Lead `call_graph` with `incomplete` when a hop timed out.
