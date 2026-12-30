---
kind: entry
status: inbox
title: symbols on a type name returns the struct body and does not say where its methods are
created: 2026-12-30
entry_kind: friction
log:
- '2026-12-30 inbox created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
severity: med
status_since: 2026-12-30
---

**Observed:** `symbols(name="RemoteEmbedder", include_body=true)` answers with the 17 lines of the struct (917 bytes). The answer does not say that the methods are in `impl RemoteEmbedder` (L192-482) and `impl Embedder for RemoteEmbedder` (L485-694), and names no next call.

**Cost:** in A-78 (72 runs of Opus 5.6 on edit tasks) 29 of 30 body reads were this call, and each was followed by a range read of the same file. No run asked for `RemoteEmbedder/embed`, which gives the whole method in one call.

**Fix to try:** when the match is a type with `impl` blocks, add one line with the blocks, their lines and the form `symbols(name="RemoteEmbedder/<method>", include_body=true)`. Measure it with the instrument of [[codescout/prompt-hamsa/2026-12-30-a-78-does-iron-law-1-make-opus-5-6-read-by-symbols-on-edit]]: the base rate of `Type/method` calls is 0 of 72 runs.

**Fix on the branch, 2026-12-30** (`2165bc876` and the commit after it): a struct or enum that is the type asked for carries one line: `methods in this file: new 11-13, …; symbols(name="Foo/<method>", path="…", include_body=true)`. On a live server it gives the methods of `RemoteEmbedder` (15) and `OutputGuard` (7), and the named call returns the body. Methods in another file, in an `impl super::Foo`, or of a Go type that is not a struct are not in the line. Its effect on agents is not known: an A/B of 24 runs gave no verdict ([[codescout/prompt-hamsa/2026-12-30-a-80-does-the-methods-line-of-symbols-make-opus-5-6-ask-for]]: too few runs asked for a type). Done when `Type/method` calls appear in the field, 14 days after the release (base rate 0 of 72 runs).
