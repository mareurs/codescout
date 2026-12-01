---
status: fixed
opened: 2026-11-17
closed: 2026-11-17
severity: high
owner: marius
related:
- docs/superpowers/plans/2026-11-17-artifact-identity-plan-e4a-derived-read-foundation.md
tags:
- cluster/transient-shared-state-lies-to-readers
kind: bug
unverified: 'The derived-path error sources named under Root cause other than the open refusal (HEAD moved, SQLITE_BUSY, a door refusal, the 60 s tool timeout) were read from code, not provoked; the tests use the deterministic open refusal of a non-database file.'
---

# BUG: `legibility_scan` and `audit_doc_refs` read a failed `get` or `find` as "absent", and lose the backlog's history and the hand-written verdicts

## Summary
The two scans that keep a tracker's state in its augmentation read that state back through
`doc(get)` and look the tracker up through `doc(find)`. Each turned an error of those calls into
"no tracker" or "no params" or "empty body", and then wrote. On the derived read path (E4a), where
`get` and `find` can now fail for new reasons, one failed read was enough to replace a backlog's
candidate history or an audit tracker's issues with a history that starts from nothing, and to put
the default text in place of the hand-written `## Verdicts` prose.

## Class fit
[[ic-12-transient-shared-state-lies-to-readers:IC-12]]: a read that fails for a transient reason (a peer commit that moves `HEAD` during the read,
a busy database, a first build that runs past the tool timeout) is reported to its reader as a
definite state, "nothing stored here", and the reader then acts on it as truth. Unlike the class's
other members, the lie is told by the reader's own error handling and not by the shared state, and
the reader is a writer, so the lie becomes permanent loss at once.

## Symptom (Effect)
- `librarian(action="legibility_scan")` with a failed `get`: the backlog's `first_seen`, `before`
  and the closed and retired rows are gone after the scan; the candidates array is replaced whole.
- The body render with a failed `get`: `update(force=true)` writes the default verdicts text over
  the hand-written `## Verdicts` section.
- `librarian(action="audit_doc_refs")` with a failed `get`: the issues' first-seen commit and time
  restart at the current scan.
- Either scan with a failed `find`: it falls through to `doc(create)`, which refuses with
  `path exists: <absolute path>`, an absolute path in a refusal.

## Reproduction
1. A temp project that is its own git repository with the committed `.gitignore` line
   `/.codescout/derived.db*`, a `Checkout` context (`testfixture::derived_ctx`).
2. Run the scan once (it creates the tracker), then write a hand-written verdict into the file.
3. Replace `.codescout/derived.db` with bytes that are not a database
   (`testfixture::break_derived_index`), so every derived read is refused.
4. Before the fix: `render_managed_body` returned `Ok` and overwrote the verdicts; `audit_doc_refs`
   with `tracker_id` rewrote the params; both `ensure_*` functions refused with `path exists: /...`.

## Environment
`feat/e4a-derived-read-20261117` at `9234f43fc`: `src/librarian/tools/legibility_scan/mod.rs`
(`load_backlog`, `render_managed_body`, `ensure_tracker`) and
`src/librarian/tools/audit_doc_refs/mod.rs` (`load_tracker_params`, `ensure_default_tracker`). Both
actions are reachable over MCP, where every context is `DerivedSource::Checkout`.

## Root cause
`load_backlog` and `load_tracker_params` ended `get::call(..).await.ok()?`, `render_managed_body`
did `.ok()...unwrap_or_default()` on the body, and both `ensure_*` functions did
`if let Ok(v) = find::call(..)`. On the old catalog a `get` of a known id hardly fails, so the
shape was harmless. The derived path adds error sources: "HEAD moved during the read; retry" (peers
commit in a shared checkout), `SQLITE_BUSY` after the 5 s busy timeout, the checkout guard, a door
refusal of a working-tree file, a refusal of the open, and the server's tool timeout on a first
build. A second defect sat behind the first: a `find` hit on the derived path whose id has no row
in the old catalog (a committed tracker no reindex has recorded) was used as a tracker id, and the
augment that followed failed.

## Evidence
- RED before the fix (2026-11-17): `a_failed_derived_read_fails_the_scan_and_keeps_the_backlog`
  panicked "a failed get of the body must fail the render: ()";
  `a_failed_derived_read_keeps_the_tracker_params` panicked "the find's refusal, not a
  fall-through to create: path exists: /dev/shm/.../docs/trackers/doc-ref-audit.md";
  `a_backlog_the_old_catalog_lacks_is_refused_naming_reindex` got
  `{"ok": true, "tracker_error": "no augmentation for artifact ..."}`;
  `a_tracker_the_old_catalog_lacks_is_refused_naming_reindex` got `Ok((id, rel))`.

## Hypotheses tried
N/A: the swallowing is read directly from the five functions.

## Fix
- `load_backlog` and `load_tracker_params` return `Result<Option<_>>` and propagate the `get`
  error; their call sites do `.await?.unwrap_or_default()`.
- `render_managed_body` does `get::call(..).await?`; `write_backlog` already warns and leaves the
  body alone when the render fails.
- `ensure_tracker` and `ensure_default_tracker` do `find::call(..).await?`. On a hit whose id has no
  old-catalog row they refuse recoverably and name `reindex`
  (`tools::refuse_without_old_row`, E4a-R10: these flows write the old catalog). The catalog lock
  is held for that one lookup only.
- `find_tracker_path` (audit) stays as it is: it only affects the reported path.
- `audit_doc_refs` still reports a failed upsert as a warning and returns its findings without
  `tracker_id`; nothing is written.

Not done here (noted by the reviewer): read `augmentation::get` and the file directly in these
flows instead of going through `get`, which would remove up to three refreshes of the derived
index (about 1.8 s after an edit) per scan.

## Fix provenance

- **SHA:** `b9efeaf3a` (`feat/e4a-derived-read-20261117`)
- **patch-id:** `3fac3dcee771`

## Tests added
- `legibility_scan::tests::a_failed_derived_read_fails_the_scan_and_keeps_the_backlog`: the render,
  `load_backlog` and the whole scan fail with the open refusal; file bytes and params unchanged.
- `legibility_scan::tests::a_backlog_the_old_catalog_lacks_is_refused_naming_reindex`.
- `audit_doc_refs::tests::a_failed_derived_read_keeps_the_tracker_params`: `load_tracker_params`
  and `ensure_default_tracker` fail with the open refusal; the audit, with and without
  `tracker_id`, leaves file bytes and params unchanged.
- `audit_doc_refs::tests::a_tracker_the_old_catalog_lacks_is_refused_naming_reindex`.

## Workarounds
None needed after the fix. Before it: retry the scan only after a `doc(get)` of the tracker
succeeds.

## Resume
Fixed in the E4a fix wave. The direct-read option above is open for a later plan.

## References
- `docs/superpowers/plans/2026-11-17-artifact-identity-plan-e4a-derived-read-foundation.md`
  (E4a-R4, E4a-R10)
- `src/librarian/tools/legibility_scan/mod.rs`, `src/librarian/tools/audit_doc_refs/mod.rs`,
  `src/librarian/tools/mod.rs` (`refuse_without_old_row`)
