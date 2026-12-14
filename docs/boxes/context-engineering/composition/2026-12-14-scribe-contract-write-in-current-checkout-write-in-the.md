---
kind: entry
status: current
title: 'scribe-contract-write-in-current-checkout: write in the current checkout'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-scribe-contract-write-in-current-checkout-write-in-the/scribe-contract-write-in-current-checkout.md sha256:49282ec7d8aa680455a6e1c2367e32479c08420aebeb6acc672d7a5913d04cec
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

**Holds:** Write in the current checkout; only when the box refuses a linked worktree, put `--project <main>` right after `box` and commit with `git -C <main>`.

**Part of:** [[2026-12-13-a-model-reads-the-librarian-and-box-guides-after-a-doc-call]]

**Provides:** [[2026-12-14-the-prompt-gives-the-scribe-its-contract]]

**Requires:** [[2026-12-14-scribe-contract-use-box-verbs-use-the-box-verbs]]
