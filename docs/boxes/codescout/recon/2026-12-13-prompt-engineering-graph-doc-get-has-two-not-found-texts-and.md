---
kind: entry
status: open
title: 'prompt-engineering-graph: doc.get has two not-found texts, and the fake knew one'
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-13
---

**What happened:** the plan's `resolve` fell through to the title search only on the error text "no committed or working-tree document". `doc.get` answers a word that holds a space with another text, "`id` is \"background fork\", which is not a document key". The unit-test fake raised the first text only, so 48 tests passed while `compose "background fork"` on the seeded collection exited 2. Found by running the verbs on real entries (Task 5 step 5).

**What I did:** `NO_DOCUMENT_TEXTS` in `scripts/lib/promptgraph.py` lists both texts; a test with a space in the word was written first and failed, then passed (commit 14faeec82).

**Worth keeping:** a fake that raises one sample of an error family hides the others. Probe the real tool with an input of each shape (a key, a missing key, a phrase) before the fake is written.
