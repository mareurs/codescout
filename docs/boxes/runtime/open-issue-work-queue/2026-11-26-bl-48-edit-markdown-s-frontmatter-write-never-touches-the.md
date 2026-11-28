---
kind: entry
status: done
title: 'BL-48: `edit_markdown`''s frontmatter write never touches the catalog'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-48
**Task:** `edit_file`'s frontmatter write never touches the catalog, so `find(kind="bug", status=…)` reports the pre-edit status indefinitely
**Status:** done
**Status note:** **done** — `518549d6`, patch-id `c424f89f…`. Installed hook mirroring `librarian_guard`'s oracle; never creates a row; 8 tests, wiring mutation-checked both ways. Residual: the server-side install is covered by nothing. Bug file archived 2026-08-30 — the status flip reproduced the bug on itself, the fix not being live in this server
**Bug:** [[2026-08-29-edit-markdown-frontmatter-desyncs-catalog-status]]
**Phase:** 1

### BL-48 — `edit_markdown`'s frontmatter write never touches the catalog

**Status:** done — fixed 2026-08-30 (`518549d6`, patch-id `c424f89f…`); bug file archived. Residual, already tracked in that file's `unverified:` and not work owed here: the server-side install at `src/server.rs:443` (`CodeScoutServer::from_parts_with_env`; it was `:374` when filed) is covered by no test.

**Valid:** dated 2026-10-01

`docs/issues/archive/2026-08-29-edit-markdown-frontmatter-desyncs-catalog-status.md`. Filed by a peer
session after two independent hits on one afternoon, one of them mine: a bug archived with
`status: fixed` on disk kept reporting `open` from `find(kind="bug", …)`, and surfaced in a
"what's open?" report. The guard at `edit_markdown.rs` correctly passes plain bug files through
(they are neither augmented nor ledgers), so catalog membership is exactly the population allowed
through whose row then lies. Corrupts the canonical triage query CLAUDE.md and the activation
bootstrap both prescribe.

**Fixed 2026-08-30 — `518549d6` on `experiments`**, patch-id
`c424f89f8aeb67eaa692eeda4a9812a13820041c`. Gate green: `fmt`, `clippy --workspace
--all-targets --features local-embed -D warnings`, `check --no-default-features
--all-targets`, full suite **4809 / 0**.

**Shape: option 1, via a hook rather than a call.** `edit_markdown` is a core tool and the
catalog lives behind `#[cfg(feature = "librarian")]`, so a direct call would compile locally and
fail CI's lean lane — the failure CLAUDE.md names explicitly. `src/util/librarian_sync.rs`
mirrors `librarian_guard`'s oracle: trait, process-wide slot, last-writer-wins for `F-51`'s
reason, no-op when unset. The two are siblings on purpose — the guard reads the catalog to
**refuse** a write; this writes the catalog after one it **allowed**.

**Why the exposed population is what it is.** The guard lets a plain catalogued file through
deliberately (`a_catalogued_but_unaugmented_file_stays_directly_editable`). Measured: **4 of 19**
live files under `docs/issues/` carry a stamped `id:`, so 15 were editable and every one could
desync. The protection was **accidental** — which is why "stamp them all" is not the fix:
`tracker-conventions` forbids stamping `id:` to guard a file, and it was tried and reverted in
`bb9a94d7`.

**Eight tests, and the ones that mattered were mutation-checked.** Four on the module core with
the hook passed explicitly; three against a real `Catalog` (status adopted, no row invented for
an uncatalogued path, silent fields preserved); one integration test in its own binary, because
the slot is process-wide and the unit-test binary contests it — server helpers install the real
syncer and would replace a recorder mid-run. Every one went straight to green, so each
load-bearing claim got a deliberate break: `status: fm.status…` → `status: row.status` fails 2 of
3 with `left: "open"`, the bug's own symptom; removing the `frontmatter_changed` gate yields
`["bug.md", "notes.md"]`; removing the call yields `[]`.

**Measured residual, stated rather than papered over.** The chain has four links and only three
are covered:

| link | covered? |
|---|---|
| `server.rs:443` installs the syncer | **no** |
| `edit_markdown` calls the sync when frontmatter changed | yes — two mutations |
| `sync_after_frontmatter_write` reaches the installed hook | yes — integration test, real global path |
| the syncer moves the catalog row | yes — real `Catalog`, mutation-checked |

Commenting out the install leaves **all eight tests green** — verified by running it, not
inferred. Closing that link needs a test that builds a real server and inspects the slot, which
is the same contested-slot problem, and it is the link `librarian_guard`'s own install has never
covered either. Suggested by `fix-embedding-transport-stage-1`, whose mutation proved the gap
rather than closing it.
